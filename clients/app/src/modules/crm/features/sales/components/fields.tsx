import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import type { GuideTopicId } from '@voxire/guide';
import React, { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { decimalSeparator, readExactAmount } from '../../../../../shared/lib/amountText';
import { BILLINGS } from '../data/model';
import FieldError from '../../../../../shared/components/FieldError';

export const Field: React.FC<{
  guide?: GuideTopicId;
  guideEnabled?: boolean;
  label: string;
  children: (id: string) => React.ReactNode;
  hint?: string;
  error?: string;
  wide?: boolean;
}> = ({ guide, guideEnabled, label, children, hint, error, wide }) => {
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
      <GuideBeside
        guide={guide}
        enabled={guideEnabled}
        className="sales-field-help min-h-11 mb-2 gap-4"
      >
        <label
          htmlFor={id}
          style={{ fontSize: 12, fontWeight: 600, color: 'var(--hub-text-muted)' }}
        >
          {label}
        </label>
      </GuideBeside>
      {children(id)}
      {error ? (
        <FieldError field={id} message={error} />
      ) : (
        hint && <span style={{ fontSize: 12, color: 'var(--hub-text-dim)' }}>{hint}</span>
      )}
    </div>
  );
};

export const FieldGrid: React.FC<React.PropsWithChildren> = ({ children }) => (
  <div
    className="sales-field-grid"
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
 * Reads an amount typed in this language ("1,500.5" or "1500,5") as the decimal
 * string the API takes ("1500.50"); "" stays empty and what cannot be read for
 * sure is null.
 */
export function parseAmountInput(input: string, language: string): string | null {
  if (input.trim() === '') return '';
  return readExactAmount(input, AMOUNT_DECIMALS, decimalSeparator(language)) ?? null;
}

export function looksLikeEmail(value: string): boolean {
  return /^[^\s@,;]+@[^\s@,;]+$/.test(value.trim());
}
