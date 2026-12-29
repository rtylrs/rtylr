import React, { useEffect, useId, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { readExactAmount } from '../../../../finance/shared/lib/amountText';
import { BILLINGS } from '../data/model';

/** Why a field was refused. A phone shows only part of a form, so it scrolls into view. */
const FieldError: React.FC<{ message: string }> = ({ message }) => {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => ref.current?.scrollIntoView?.({ block: 'nearest' }), [message]);
  return (
    <span ref={ref} role="alert" style={{ fontSize: 12, color: '#ef4444' }}>
      {message}
    </span>
  );
};

export const Field: React.FC<{
  label: string;
  children: (id: string) => React.ReactNode;
  hint?: string;
  error?: string;
  wide?: boolean;
}> = ({ label, children, hint, error, wide }) => {
  const id = useId();
  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 4,
        gridColumn: wide ? '1 / -1' : undefined,
        minWidth: 0,
      }}
    >
      <label htmlFor={id} style={{ fontSize: 12, fontWeight: 600, color: 'var(--hub-text-muted)' }}>
        {label}
      </label>
      {children(id)}
      {error ? (
        <FieldError message={error} />
      ) : (
        hint && <span style={{ fontSize: 12, color: 'var(--hub-text-dim)' }}>{hint}</span>
      )}
    </div>
  );
};

export const FieldGrid: React.FC<React.PropsWithChildren> = ({ children }) => (
  <div
    style={{
      display: 'grid',
      gridTemplateColumns: 'repeat(auto-fit, minmax(200px, 1fr))',
      gap: 12,
    }}
  >
    {children}
  </div>
);

export const TextInput: React.FC<
  { id: string; value?: string; onChange: (value: string) => void } & Omit<
    React.InputHTMLAttributes<HTMLInputElement>,
    'value' | 'onChange' | 'id'
  >
> = ({ id, value, onChange, ...props }) => (
  <input
    id={id}
    className="sales-input"
    value={value ?? ''}
    onChange={(event) => onChange(event.target.value)}
    {...props}
  />
);

export const BillingSelect: React.FC<{
  id: string;
  value?: string;
  onChange: (value: string) => void;
}> = ({ id, value, onChange }) => {
  const { t } = useTranslation();
  return (
    <select
      id={id}
      className="sales-select"
      style={{ maxWidth: 'none' }}
      value={value || 'one_time'}
      onChange={(event) => onChange(event.target.value)}
    >
      {BILLINGS.map((billing) => (
        <option key={billing} value={billing}>
          {t(`crmSales.billing.${billing}`)}
        </option>
      ))}
    </select>
  );
};

/** The CRM keeps two decimals in every currency. The API refuses a third. */
const AMOUNT_DECIMALS = 2;

/**
 * Reads a typed amount ("1,500.5" or "1500,5") as the decimal string the API
 * takes ("1500.50"); "" stays empty and what cannot be read for sure is null.
 */
export function parseAmountInput(input: string): string | null {
  if (input.trim() === '') return '';
  return readExactAmount(input, AMOUNT_DECIMALS) ?? null;
}

export function looksLikeEmail(value: string): boolean {
  return /^[^\s@,;]+@[^\s@,;]+$/.test(value.trim());
}
