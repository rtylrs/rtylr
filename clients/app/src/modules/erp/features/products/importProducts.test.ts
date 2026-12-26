import { describe, expect, it, vi } from 'vitest';
import type { CSVRow } from '../../shared/components/ImportCSV';
import { importProducts, skuKey, toCreateProductInput } from './importProducts';

const row = {
  name: 'Espresso Beans',
  sku: 'ESP-01',
  category_id: '2',
  supplier_id: '7',
  stock_quantity: '12',
  sale_price: '25.50',
};

function file(...rows: Array<Record<string, string>>): CSVRow[] {
  return rows.map((values, index) => ({ number: index + 2, values: { ...row, ...values } }));
}

function numbered(count: number): CSVRow[] {
  return file(...Array.from({ length: count }, (_, i) => ({ sku: `SKU-${i + 1}` })));
}

/** Answers like the API: it keeps what it saved, and refuses or drops the chosen SKUs. */
function shop(options: { refuse?: string; noAnswer?: string } = {}) {
  const saved: string[] = [];
  const createProduct = vi.fn(async ({ sku = '' }: { sku?: string }) => {
    if (sku === options.refuse) {
      throw Object.assign(new Error('Request failed with status 404'), { statusCode: 404 });
    }
    saved.push(sku);
    if (sku === options.noAnswer) throw new TypeError('Failed to fetch');
  });
  const skuExists = vi.fn(async (sku: string) =>
    saved.some((existing) => skuKey(existing) === skuKey(sku))
  );
  return { saved, createProduct, skuExists };
}

describe('product CSV import', () => {
  it('maps CSV values to the generated create-product request', () => {
    expect(toCreateProductInput(row, 2)).toMatchObject({
      categoryId: '2',
      supplierId: '7',
      name: 'Espresso Beans',
      sku: 'ESP-01',
      barcode: 'ESP-01',
      description: 'Espresso Beans',
      unit: 'pcs',
      stockQuantity: 12,
      salePrice: 25.5,
    });
  });

  it('saves every row and reports the number saved', async () => {
    const { saved, createProduct, skuExists } = shop();

    await expect(importProducts(numbered(2), createProduct, skuExists)).resolves.toEqual({
      saved: 2,
      remaining: [],
    });
    expect(saved).toEqual(['SKU-1', 'SKU-2']);
  });

  it('validates every row before creating anything, so a later bad row leaves no partial import', async () => {
    const { createProduct, skuExists } = shop();

    await expect(
      importProducts(
        file({}, { sku: 'ESP-02' }, { sku: 'ESP-03', supplier_id: 'North Roast' }),
        createProduct,
        skuExists
      )
    ).rejects.toThrow('Row 4: supplier_id must be a positive numeric ID');
    expect(createProduct).not.toHaveBeenCalled();
  });

  it('continues after a refused row without saving any earlier row again', async () => {
    const { saved, createProduct, skuExists } = shop({ refuse: 'SKU-60' });
    const rows = numbered(100);

    const first = await importProducts(rows, createProduct, skuExists);
    expect(first).toMatchObject({ saved: 59, stop: { kind: 'rowFailed', row: { number: 61 } } });
    expect(first.remaining).toHaveLength(41);

    const second = await importProducts(first.remaining, createProduct, skuExists);
    expect(second).toMatchObject({ saved: 40, stop: { kind: 'rowFailed', row: { number: 61 } } });
    expect(second.remaining).toEqual([rows[59]]);
    expect(saved).toHaveLength(99);
    expect(new Set(saved).size).toBe(99);
  });

  it('refuses every row of a file that was already imported', async () => {
    const { saved, createProduct, skuExists } = shop();
    const rows = numbered(3);
    await importProducts(rows, createProduct, skuExists);

    await expect(importProducts(rows, createProduct, skuExists)).resolves.toEqual({
      saved: 0,
      remaining: [],
      stop: { kind: 'refused', repeated: [], existing: rows },
    });
    expect(saved).toHaveLength(3);
  });

  it('refuses rows that share a SKU, whatever the case, accents or spaces', async () => {
    const { createProduct, skuExists } = shop();
    const rows = file({ sku: 'Café-1' }, { sku: 'TEA-1' }, { sku: ' CAFE-1 ' });

    await expect(importProducts(rows, createProduct, skuExists)).resolves.toEqual({
      saved: 0,
      remaining: [rows[1]],
      stop: { kind: 'refused', repeated: [rows[0], rows[2]], existing: [] },
    });
    expect(createProduct).not.toHaveBeenCalled();
  });

  it('asks for the missing SKU instead of calling rows without one repeated', async () => {
    const { createProduct, skuExists } = shop();

    await expect(
      importProducts(file({ sku: '' }, { sku: ' ' }), createProduct, skuExists)
    ).rejects.toThrow('Row 2: sku is required');
    expect(createProduct).not.toHaveBeenCalled();
  });

  it('saves nothing when the existing SKUs cannot be checked', async () => {
    const { createProduct } = shop();
    const error = new Error('Request failed with status 500');
    const rows = numbered(8);

    await expect(
      importProducts(rows, createProduct, vi.fn().mockRejectedValue(error))
    ).resolves.toEqual({ saved: 0, remaining: rows, stop: { kind: 'lookupFailed', error } });
    expect(createProduct).not.toHaveBeenCalled();
  });

  it('never sends a row again when the server gave no answer for it', async () => {
    const { saved, createProduct, skuExists } = shop({ noAnswer: 'SKU-2' });
    const rows = numbered(4);

    const first = await importProducts(rows, createProduct, skuExists);
    expect(first).toEqual({
      saved: 1,
      remaining: [rows[2], rows[3]],
      stop: { kind: 'rowUnclear', row: rows[1] },
    });

    await importProducts(first.remaining, createProduct, skuExists);
    expect(saved).toEqual(['SKU-1', 'SKU-2', 'SKU-3', 'SKU-4']);
  });

  it.each([408, 500, 502, 504])('treats status %i as no clear answer', async (statusCode) => {
    const createProduct = vi.fn().mockRejectedValue(Object.assign(new Error(), { statusCode }));

    const result = await importProducts(numbered(1), createProduct, async () => false);
    expect(result).toMatchObject({ remaining: [], stop: { kind: 'rowUnclear' } });
  });
});
