import React, { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertCircle, Trash2 } from 'lucide-react';
import CurrencyInput from './CurrencyInput';
import MoneyDisplay from './MoneyDisplay';
import QuantityInput from './QuantityInput';
import { majorToMinor, minorToMajor } from '../lib/money';
import { useSettings } from '../lib/settings';
import { inputStyle, invalidStyle, labelStyle } from '../lib/tokens';
import { computeTaxBreakdown, roundMoney } from '../lib/tax';

export interface LineItem {
  id: string;
  description: string;
  quantity: number;
  unitPrice: number;
  taxRate: number;
}

export type MissingField = 'description' | 'quantity' | 'price';

const MISSING_TEXT = {
  description: 'financeInvoices.lineItem.descriptionMissing',
  quantity: 'financeInvoices.lineItem.quantityMissing',
  price: 'financeInvoices.lineItem.priceMissing',
} as const;

interface LineItemRowProps {
  item: LineItem;
  /** Its place in the list, from 1: names the line its remove button acts on. */
  lineNumber: number;
  onChange: (item: LineItem) => void;
  onRemove: () => void;
  disabled?: boolean;
  /** The fields to mark, each with a message on what it needs. */
  missing?: MissingField[];
}

const cellClass = 'block min-w-0 p-0 sm:table-cell sm:p-[8px]';
const fieldCellClass = `${cellClass} sm:align-top`;
const labelClass = 'mb-1 block sm:hidden';
// Letter spacing pulls joined Arabic letters apart.
const fieldLabelStyle = { ...labelStyle, letterSpacing: 'normal' };

/**
 * One line of the item table. Below `sm` its cells stack into a card, and the
 * roles are spelled out because a display class can strip them from a table.
 */
const LineItemRow: React.FC<LineItemRowProps> = ({
  item,
  lineNumber,
  onChange,
  onRemove,
  disabled,
  missing = [],
}) => {
  const { t } = useTranslation('financeCommon');
  const currency = useSettings((s) => s.currency);
  const subtotal = roundMoney(item.quantity * item.unitPrice);
  const breakdown = computeTaxBreakdown({ subtotal, taxRate: item.taxRate });
  const total = breakdown.total;
  const fieldId = useId();
  // Read by `aria-labelledby`, which keeps the name where the label is not drawn.
  const label = (field: string, text: string) => (
    <label
      id={`${fieldId}-${field}-label`}
      htmlFor={`${fieldId}-${field}`}
      className={labelClass}
      style={fieldLabelStyle}
    >
      {text}
    </label>
  );

  const errorId = (field: MissingField): string | undefined =>
    missing.includes(field) ? `${fieldId}-${field}-error` : undefined;
  const error = (field: MissingField) =>
    missing.includes(field) && (
      <span
        id={errorId(field)}
        className="mt-1 flex items-start gap-1 text-start"
        style={{ fontSize: 12, lineHeight: 1.4, color: 'var(--hub-text)' }}
      >
        <AlertCircle
          size={13}
          aria-hidden
          style={{ color: 'var(--finance-danger)', flexShrink: 0, marginTop: 2 }}
        />
        {t(MISSING_TEXT[field])}
      </span>
    );

  return (
    <tr
      role="row"
      className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_44px] gap-x-2 gap-y-3 py-4 first:pt-0 sm:table-row sm:py-0 [&_input]:min-h-[44px] sm:[&_input]:min-h-0"
      style={{ borderBottom: '1px solid var(--hub-border)' }}
    >
      <td role="cell" className={`${fieldCellClass} col-span-3 sm:w-[40%]`}>
        {label('description', t('financeInvoices.preview.description'))}
        <input
          id={`${fieldId}-description`}
          aria-labelledby={`${fieldId}-description-label`}
          dir="auto"
          className="text-left [[dir='rtl']_&]:text-right"
          value={item.description}
          onChange={(e) => onChange({ ...item, description: e.target.value })}
          placeholder={t('financeCommon.description')}
          disabled={disabled}
          aria-invalid={missing.includes('description') || undefined}
          aria-describedby={errorId('description')}
          style={missing.includes('description') ? { ...inputStyle, ...invalidStyle } : inputStyle}
        />
        {error('description')}
      </td>
      <td role="cell" className={`${fieldCellClass} sm:w-[90px]`}>
        {label('quantity', t('financeInvoices.preview.qty'))}
        <QuantityInput
          id={`${fieldId}-quantity`}
          labelledBy={`${fieldId}-quantity-label`}
          value={item.quantity}
          step={1}
          accepts={(v) => Number(v.toFixed(3)) > 0}
          onChange={(quantity) => onChange({ ...item, quantity })}
          disabled={disabled}
          invalid={missing.includes('quantity')}
          describedBy={errorId('quantity')}
        />
        {error('quantity')}
      </td>
      <td role="cell" className={`${fieldCellClass} col-span-2 sm:w-[140px]`}>
        {label('price', t('financeInvoices.preview.price'))}
        <CurrencyInput
          id={`${fieldId}-price`}
          labelledBy={`${fieldId}-price-label`}
          value={majorToMinor(item.unitPrice, currency)}
          onChange={(v) => onChange({ ...item, unitPrice: minorToMajor(v, currency) })}
          disabled={disabled}
          invalid={missing.includes('price')}
          describedBy={errorId('price')}
        />
        {error('price')}
      </td>
      <td role="cell" className={`${fieldCellClass} sm:w-[90px]`}>
        {label('tax', t('financeInvoices.lineItem.tax'))}
        <QuantityInput
          id={`${fieldId}-tax`}
          labelledBy={`${fieldId}-tax-label`}
          value={item.taxRate}
          step={0.1}
          accepts={(v) => v >= 0}
          onChange={(taxRate) => onChange({ ...item, taxRate })}
          disabled={disabled}
        />
      </td>
      <td
        role="cell"
        className={`${cellClass} text-start [overflow-wrap:anywhere] sm:w-[120px] sm:text-end sm:[overflow-wrap:normal]`}
        style={{
          fontSize: 13,
          color: 'var(--hub-text)',
          fontWeight: 600,
        }}
      >
        <span className={labelClass} style={fieldLabelStyle}>
          {t('financeInvoices.preview.total')}
        </span>
        <MoneyDisplay
          amount={total}
          className="flex min-h-[44px] items-center sm:inline sm:min-h-0"
          style={{ unicodeBidi: 'isolate' }}
        />
      </td>
      <td role="cell" className={`${cellClass} self-end sm:w-[32px]`}>
        <button
          type="button"
          className="inline-flex min-h-[44px] min-w-[44px] items-center justify-center sm:inline-block sm:min-h-0 sm:min-w-0"
          aria-label={t('financeInvoices.lineItem.removeNumber', { number: lineNumber })}
          onClick={onRemove}
          disabled={disabled}
          style={{
            background: 'none',
            border: 'none',
            cursor: 'pointer',
            color: 'var(--finance-danger)',
            padding: 4,
          }}
          title={t('financeInvoices.lineItem.remove')}
        >
          <Trash2 size={14} />
        </button>
      </td>
    </tr>
  );
};

export default LineItemRow;
