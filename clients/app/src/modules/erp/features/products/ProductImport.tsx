import { getOneKitErrorMessage } from '@voxire/api';
import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ImportCSV, { type CSVRow, type ImportOutcome } from '../../shared/components/ImportCSV';
import { importProducts } from './importProducts';
import { productSkuExists, useCreateProduct } from './useProducts';

export default function ProductImport() {
  const { t } = useTranslation();
  const createProduct = useCreateProduct();
  const open = useRef(false);

  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);

  // The isolate marks keep each "row (SKU)" in one piece inside Arabic text.
  const label = (row: CSVRow): string => `\u2068${row.number} (${row.values.sku.trim()})\u2069`;
  const list = (rows: CSVRow[]): string => rows.map(label).join(', ');

  const importRows = async (rows: CSVRow[]): Promise<ImportOutcome> => {
    const { saved, remaining, stop } = await importProducts(
      rows,
      (input) => createProduct.mutateAsync(input),
      productSkuExists,
      () => open.current
    );
    if (!stop) return { saved, remaining };

    switch (stop.kind) {
      case 'refused': {
        const notices = [t('erp.products.import.refused')];
        if (stop.repeated.length > 0) {
          notices.push(t('erp.products.import.repeated', { rows: list(stop.repeated) }));
        }
        if (stop.existing.length > 0) {
          notices.push(t('erp.products.import.existing', { rows: list(stop.existing) }));
        }
        return { saved, remaining, notices };
      }
      case 'lookupFailed': {
        const reason = getOneKitErrorMessage(stop.error, t('erp.products.import.noReason'));
        return {
          saved,
          remaining,
          notices: [t('erp.products.import.lookupFailed', { reason })],
        };
      }
      case 'rowFailed': {
        const reason = getOneKitErrorMessage(stop.error, t('erp.products.import.noReason'));
        return {
          saved,
          remaining,
          notices: [
            t('erp.products.import.saved', { saved }),
            t('erp.products.import.rowFailed', { row: label(stop.row), reason }),
            t('erp.products.import.continue'),
          ],
        };
      }
      case 'rowUnclear':
        return {
          saved,
          remaining,
          notices: [t('erp.products.import.saved', { saved })],
          check: t('erp.products.import.rowUnclear', { row: label(stop.row) }),
        };
      case 'left':
        return {
          saved,
          remaining,
          notices: [t('erp.products.import.saved', { saved }), t('erp.products.import.left')],
        };
    }
  };

  const runImport = async (rows: CSVRow[]): Promise<ImportOutcome> => {
    const outcome = await importRows(rows);
    const lines = [outcome.check, ...(outcome.notices ?? [])].filter(Boolean);
    // The dialog went away with the page, so a toast has to tell the person.
    if (!open.current && lines.length > 0) {
      toast.warning(lines.join(' '), { duration: Infinity, closeButton: true });
    }
    return outcome;
  };

  return (
    <ImportCSV
      onImport={runImport}
      expectedColumns={[
        'name',
        'sku',
        'category_id',
        'supplier_id',
        'barcode',
        'description',
        'unit',
        'stock_quantity',
        'cost_price',
        'sale_price',
      ]}
    />
  );
}
