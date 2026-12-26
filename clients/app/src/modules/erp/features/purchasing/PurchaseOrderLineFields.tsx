import React from 'react';
import { Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';

export interface LineDraft {
  productId: string;
  quantityOrdered: string;
  unitCost: string;
}

export const EMPTY_LINE: LineDraft = { productId: '', quantityOrdered: '', unitCost: '' };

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
  /** Rows to mark as needing attention. */
  invalid?: ReadonlySet<number>;
}> = ({ items, onChange, products, invalid }) => {
  const { t } = useTranslation();
  const update = (index: number, field: keyof LineDraft, value: string) =>
    onChange(items.map((item, i) => (i === index ? { ...item, [field]: value } : item)));
  const fieldStyle = (index: number): React.CSSProperties =>
    invalid?.has(index) ? { ...FIELD, borderColor: 'var(--erp-danger)' } : FIELD;

  return (
    <>
      {items.map((item, idx) => (
        <div
          key={idx}
          className="flex flex-wrap gap-1 items-center sm:flex-nowrap"
          data-testid="purchase-order-line-fields"
        >
          <select
            value={item.productId}
            onChange={(e) => update(idx, 'productId', e.target.value)}
            aria-label={t('erpCommon.product')}
            aria-invalid={invalid?.has(idx) || undefined}
            className="min-w-0 basis-full flex-1 px-2 py-1.5 rounded-lg text-xs outline-none sm:basis-auto"
            style={fieldStyle(idx)}
          >
            <option value="">{t('erpCommon.product')}</option>
            {products.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <input
            type="number"
            min="1"
            value={item.quantityOrdered}
            onChange={(e) => update(idx, 'quantityOrdered', e.target.value)}
            placeholder={t('erpCommon.qtyShort')}
            aria-label={t('erpCommon.qtyShort')}
            aria-invalid={invalid?.has(idx) || undefined}
            className="w-14 px-2 py-1.5 rounded-lg text-xs outline-none"
            style={fieldStyle(idx)}
          />
          <input
            type="number"
            min="0"
            step="0.01"
            value={item.unitCost}
            onChange={(e) => update(idx, 'unitCost', e.target.value)}
            placeholder={t('erp.purchasing.cost')}
            aria-label={t('erp.purchasing.cost')}
            aria-invalid={invalid?.has(idx) || undefined}
            className="w-16 px-2 py-1.5 rounded-lg text-xs outline-none"
            style={fieldStyle(idx)}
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
      ))}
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
