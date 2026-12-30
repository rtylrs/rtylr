import React, { useId } from 'react';
import { Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import NumberField from '../../../../shared/components/NumberField';
import LineProblems, { problemProps } from '../../shared/components/LineProblems';
import {
  shownProblems,
  type LineField,
  type LineState,
  type LineValues,
} from '../../shared/lib/draftLines';

export interface LineDraft extends LineState {
  productId: string;
  quantityOrdered: string;
  unitCost: string;
}

export const EMPTY_LINE: LineDraft = { productId: '', quantityOrdered: '', unitCost: '' };

/** Quantities are stored to 3 places, so the server refuses less than this. */
const MIN_QUANTITY = 0.001;

export const purchaseLineValues = (line: LineDraft): LineValues => ({
  productId: line.productId,
  quantity: line.quantityOrdered,
  cost: line.unitCost,
  minQuantity: MIN_QUANTITY,
});

export const withZeroCost = (line: LineDraft): LineDraft => ({ ...line, unitCost: '0' });

const FIELD: React.CSSProperties = {
  background: 'var(--hub-input-bg)',
  border: '1px solid var(--hub-border)',
  color: 'var(--hub-text)',
};

/** The product, quantity and cost rows of a purchase order, shared by create and edit. */
const PurchaseOrderLineFields: React.FC<{
  items: LineDraft[];
  onChange: (items: LineDraft[]) => void;
  products: Array<{ id?: string; name?: string }>;
  /** The decimal mark that the numbers are read with. */
  decimal: string;
}> = ({ items, onChange, products, decimal }) => {
  const { t } = useTranslation();
  const formId = useId();
  const update = (index: number, field: keyof typeof EMPTY_LINE, value: string) =>
    onChange(items.map((item, i) => (i === index ? { ...item, [field]: value } : item)));

  return (
    <>
      {items.map((item, idx) => {
        const id = `${formId}-${idx}`;
        const problems = shownProblems(purchaseLineValues(item), item, decimal);
        const field = (name: LineField) => {
          const problem = problemProps(id, problems, name);
          const style = problem['data-problem']
            ? { ...FIELD, border: '1px solid var(--erp-danger)' }
            : FIELD;
          return { ...problem, style };
        };
        return (
          <div key={idx}>
            <div
              className="flex flex-wrap gap-1 items-center sm:flex-nowrap"
              data-testid="purchase-order-line-fields"
            >
              <select
                value={item.productId}
                onChange={(e) => update(idx, 'productId', e.target.value)}
                aria-label={t('erpCommon.product')}
                {...field('product')}
                className="min-w-0 basis-full flex-1 px-2 py-1.5 rounded-lg text-xs outline-none sm:basis-auto"
              >
                <option value="">{t('erpCommon.product')}</option>
                {products.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
              <NumberField
                value={item.quantityOrdered}
                onChange={(text) => update(idx, 'quantityOrdered', text)}
                placeholder={t('erpCommon.qtyShort')}
                aria-label={t('erpCommon.qtyShort')}
                {...field('quantity')}
                className="w-20 px-2 py-1.5 rounded-lg text-xs outline-none"
              />
              <NumberField
                value={item.unitCost}
                onChange={(text) => update(idx, 'unitCost', text)}
                placeholder={t('erp.purchasing.cost')}
                aria-label={t('erp.purchasing.cost')}
                {...field('cost')}
                className="w-20 px-2 py-1.5 rounded-lg text-xs outline-none"
              />
              <button
                type="button"
                onClick={() => onChange(items.filter((_, i) => i !== idx))}
                disabled={items.length === 1}
                aria-label={t('erp.purchasing.form.removeItem')}
                className="flex items-center justify-center p-1 rounded disabled:opacity-30"
                style={{ color: 'var(--hub-text-muted)' }}
              >
                <Trash2 size={12} />
              </button>
            </div>
            <LineProblems id={id} problems={problems} />
          </div>
        );
      })}
      <button
        type="button"
        onClick={() => onChange([...items, { ...EMPTY_LINE }])}
        className="text-xs"
        style={{ color: 'var(--hub-text-muted)' }}
      >
        {t('erp.purchasing.form.addItem')}
      </button>
    </>
  );
};

export default PurchaseOrderLineFields;
