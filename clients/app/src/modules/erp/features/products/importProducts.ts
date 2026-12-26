import type { CreateProductRequest } from '@voxire/voxie/erp/product/v1/types';
import type { CSVRow } from '../../shared/components/ImportCSV';

export type ProductImportRow = Record<string, string>;
export type CreateProduct = (input: CreateProductRequest) => Promise<unknown>;
export type SkuExists = (sku: string) => Promise<boolean>;

function value(row: ProductImportRow, ...keys: string[]): string {
  for (const key of keys) {
    const candidate = row[key]?.trim();
    if (candidate) return candidate;
  }
  return '';
}

function required(
  row: ProductImportRow,
  rowNumber: number,
  label: string,
  ...keys: string[]
): string {
  const result = value(row, ...keys);
  if (!result) throw new Error(`Row ${rowNumber}: ${label} is required`);
  return result;
}

function id(row: ProductImportRow, rowNumber: number, label: string, ...keys: string[]): string {
  const result = required(row, rowNumber, label, ...keys);
  if (!/^\d+$/.test(result) || Number(result) <= 0) {
    throw new Error(`Row ${rowNumber}: ${label} must be a positive numeric ID`);
  }
  return result;
}

function nonNegativeNumber(
  row: ProductImportRow,
  rowNumber: number,
  label: string,
  ...keys: string[]
): number {
  const result = value(row, ...keys);
  if (!result) return 0;
  const parsed = Number(result);
  if (!Number.isFinite(parsed) || parsed < 0) {
    throw new Error(`Row ${rowNumber}: ${label} must be a non-negative number`);
  }
  return parsed;
}

function booleanValue(row: ProductImportRow, ...keys: string[]): boolean | undefined {
  const result = value(row, ...keys).toLowerCase();
  if (!result) return undefined;
  if (['true', '1', 'yes'].includes(result)) return true;
  if (['false', '0', 'no'].includes(result)) return false;
  return undefined;
}

export function toCreateProductInput(
  row: ProductImportRow,
  rowNumber: number
): CreateProductRequest {
  const name = required(row, rowNumber, 'name', 'name');
  const sku = required(row, rowNumber, 'sku', 'sku');

  return {
    categoryId: id(row, rowNumber, 'category_id', 'category_id', 'category'),
    supplierId: id(row, rowNumber, 'supplier_id', 'supplier_id', 'supplier'),
    name,
    sku,
    barcode: value(row, 'barcode') || sku,
    description: value(row, 'description') || name,
    unit: value(row, 'unit') || 'pcs',
    stockQuantity: nonNegativeNumber(row, rowNumber, 'stock_quantity', 'stock_quantity', 'stock'),
    costPrice: nonNegativeNumber(row, rowNumber, 'cost_price', 'cost_price', 'costPrice'),
    salePrice: nonNegativeNumber(row, rowNumber, 'sale_price', 'sale_price', 'salePrice'),
    lowStockThreshold: nonNegativeNumber(
      row,
      rowNumber,
      'low_stock_threshold',
      'low_stock_threshold',
      'lowStock'
    ),
    reorderQuantity: nonNegativeNumber(
      row,
      rowNumber,
      'reorder_quantity',
      'reorder_quantity',
      'reorderPoint'
    ),
    isActive: booleanValue(row, 'is_active') ?? true,
    trackInventory: booleanValue(row, 'track_inventory') ?? true,
    currency: value(row, 'currency') || 'USD',
  };
}

/**
 * Two SKUs are the same when MySQL says so: the SKU column ignores letter case,
 * accents and spaces at the end.
 */
export function skuKey(sku: string): string {
  return sku.normalize('NFKD').replace(/\p{M}/gu, '').trim().toLowerCase();
}

export type ImportStop =
  | { kind: 'refused'; repeated: CSVRow[]; existing: CSVRow[] }
  | { kind: 'lookupFailed'; error: unknown }
  | { kind: 'rowFailed'; row: CSVRow; error: unknown }
  | { kind: 'rowUnclear'; row: CSVRow }
  | { kind: 'left' };

export interface ProductImportResult {
  saved: number;
  /** Rows that are safe to send with the next import. */
  remaining: CSVRow[];
  /** Why the import ended early. Not set when every row was saved. */
  stop?: ImportStop;
}

/** True when the product was certainly not saved: the server refused it, or it was never sent. */
function wasRefused(error: unknown): boolean {
  if (error instanceof TypeError) return error.message.startsWith('invalid request');
  if (!error || typeof error !== 'object' || !('statusCode' in error)) return false;
  const status = Number(error.statusCode);
  return status >= 400 && status < 500 && status !== 408;
}

const SKU_LOOKUPS_AT_ONCE = 5;

async function findExisting(rows: CSVRow[], skuExists: SkuExists): Promise<Set<CSVRow>> {
  const existing = new Set<CSVRow>();
  for (let i = 0; i < rows.length; i += SKU_LOOKUPS_AT_ONCE) {
    await Promise.all(
      rows.slice(i, i + SKU_LOOKUPS_AT_ONCE).map(async (row) => {
        if (await skuExists(value(row.values, 'sku'))) existing.add(row);
      })
    );
  }
  return existing;
}

export async function importProducts(
  rows: CSVRow[],
  createProduct: CreateProduct,
  skuExists: SkuExists,
  /** False once the person left the page: they could start the same file again. */
  isOpen: () => boolean = () => true
): Promise<ProductImportResult> {
  // Validate every row before creating anything so one bad row cannot leave earlier rows behind.
  const inputs = rows.map((row) => toCreateProductInput(row.values, row.number));

  const uses = new Map<string, number>();
  for (const { sku } of inputs) uses.set(skuKey(sku), (uses.get(skuKey(sku)) ?? 0) + 1);
  const isRepeated = (row: CSVRow): boolean =>
    (uses.get(skuKey(value(row.values, 'sku'))) ?? 0) > 1;
  const repeated = rows.filter(isRepeated);
  const unique = rows.filter((row) => !isRepeated(row));

  let existing: Set<CSVRow>;
  try {
    existing = await findExisting(unique, skuExists);
  } catch (error) {
    return { saved: 0, remaining: rows, stop: { kind: 'lookupFailed', error } };
  }
  if (repeated.length > 0 || existing.size > 0) {
    return {
      saved: 0,
      remaining: unique.filter((row) => !existing.has(row)),
      stop: { kind: 'refused', repeated, existing: unique.filter((row) => existing.has(row)) },
    };
  }

  for (const [index, row] of rows.entries()) {
    if (!isOpen()) return { saved: index, remaining: rows.slice(index), stop: { kind: 'left' } };
    try {
      await createProduct(inputs[index]);
    } catch (error) {
      const later = rows.slice(index + 1);
      if (!wasRefused(error)) {
        // It may have been saved, so it must not be sent a second time.
        return { saved: index, remaining: later, stop: { kind: 'rowUnclear', row } };
      }
      // Last, so that it cannot block the rows after it on the next import.
      return {
        saved: index,
        remaining: [...later, row],
        stop: { kind: 'rowFailed', row, error },
      };
    }
  }
  return { saved: rows.length, remaining: [] };
}
