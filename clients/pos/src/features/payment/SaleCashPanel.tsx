import React from 'react';
import { useTranslation } from 'react-i18next';
import type { TillCurrency } from '../../shared/stores/tillCurrencyStore';
import { formatCurrency } from '../../shared/utils/format';
import ReadAs from '../../shared/components/ReadAs';
import { amountDueIn, readCash, type SaleCashPlan, type TenderRow } from './saleCashWorkflow';

interface SaleCashPanelProps {
  /** What the sale takes in cash, in the drawer's currency. */
  cashPart: number;
  drawerCurrency: string;
  /** The base first, then every other currency the business takes. */
  currencies: TillCurrency[];
  rows: TenderRow[];
  onRowsChange: (rows: TenderRow[]) => void;
  changeCurrency: string;
  onChangeCurrency: (code: string) => void;
  plan: SaleCashPlan;
}

const MAX_ROWS = 10;

const chipClass = (active: boolean): string =>
  `h-11 min-w-16 px-3 rounded-lg text-xs font-semibold ${
    active ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
  }`;

/**
 * Cash taken in any currency the business accepts: one row per currency the
 * customer hands over, and the currency the change goes back in. The change
 * and what is still due are worked out at the till's rates, exactly.
 */
const SaleCashPanel: React.FC<SaleCashPanelProps> = ({
  cashPart,
  drawerCurrency,
  currencies,
  rows,
  onRowsChange,
  changeCurrency,
  onChangeCurrency,
  plan,
}) => {
  const { t } = useTranslation();
  const used = new Set(rows.map((row) => row.currency));
  const nextCurrency = currencies.find((c) => !used.has(c.code))?.code;

  const updateRow = (index: number, patch: Partial<TenderRow>): void => {
    onRowsChange(rows.map((row, i) => (i === index ? { ...row, ...patch } : row)));
  };

  return (
    <div className="space-y-3">
      <div className="text-xs font-semibold uppercase tracking-wide text-pos-muted">
        {t('payment.saleCash.paidIn')}
      </div>
      {rows.map((row, index) => {
        const currency = currencies.find((c) => c.code === row.currency);
        const due = amountDueIn({ cashPart, drawerCurrency, currency: row.currency, currencies });
        const inputId = `sale-cash-amount-${index}`;
        return (
          <div key={index} className="space-y-2 rounded-xl border border-pos-border p-3">
            <div
              className="flex flex-wrap gap-2"
              role="group"
              aria-label={t('payment.saleCash.paidIn')}
            >
              {currencies.map((c) => (
                <button
                  key={c.code}
                  type="button"
                  aria-pressed={row.currency === c.code}
                  disabled={row.currency !== c.code && used.has(c.code)}
                  onClick={() => updateRow(index, { currency: c.code })}
                  className={`${chipClass(row.currency === c.code)} disabled:opacity-40`}
                >
                  {c.code}
                </button>
              ))}
            </div>
            <label htmlFor={inputId} className="sr-only">
              {t('payment.saleCash.amountIn', { currency: row.currency })}
            </label>
            <div className="flex gap-2">
              <input
                id={inputId}
                dir="ltr"
                inputMode="decimal"
                className="w-full h-12 bg-pos-input border border-pos-border rounded-xl px-4 text-pos-text text-base outline-none focus:border-white/20 transition-colors"
                type="text"
                value={row.amountInput}
                aria-describedby={`${inputId}-read`}
                aria-invalid={plan.problemCurrency === row.currency || undefined}
                onChange={(e) => updateRow(index, { amountInput: e.target.value })}
                placeholder={due !== null ? formatCurrency(due, row.currency) : row.currency}
              />
              {rows.length > 1 && (
                <button
                  type="button"
                  onClick={() => onRowsChange(rows.filter((_, i) => i !== index))}
                  className="h-12 min-w-11 shrink-0 whitespace-nowrap px-3 rounded-xl bg-white/8 text-pos-text text-xs font-semibold"
                >
                  {t('payment.saleCash.remove', { currency: row.currency })}
                </button>
              )}
            </div>
            <ReadAs id={`${inputId}-read`} typed={row.amountInput} value={readCash(row.amountInput)} unit={row.currency} />
            {due !== null && currency && (
              <p className="text-xs text-pos-muted">
                {t('payment.saleCash.dueIn', { amount: formatCurrency(due, currency.code) })}
              </p>
            )}
          </div>
        );
      })}

      {nextCurrency && rows.length < MAX_ROWS && (
        <button
          type="button"
          onClick={() => onRowsChange([...rows, { currency: nextCurrency, amountInput: '' }])}
          className="w-full h-11 rounded-xl border border-dashed border-pos-border text-pos-text text-xs font-semibold"
        >
          {t('payment.saleCash.addCurrency')}
        </button>
      )}

      <div className="space-y-2" role="group" aria-label={t('payment.saleCash.changeIn')}>
        <div className="text-xs font-semibold uppercase tracking-wide text-pos-muted">
          {t('payment.saleCash.changeIn')}
        </div>
        <div className="flex flex-wrap gap-2">
          {currencies.map((c) => (
            <button
              key={c.code}
              type="button"
              aria-pressed={changeCurrency === c.code}
              onClick={() => onChangeCurrency(c.code)}
              className={chipClass(changeCurrency === c.code)}
            >
              {c.code}
            </button>
          ))}
        </div>
      </div>

      <div className="text-center text-sm font-medium" aria-live="polite">
        {plan.problem === 'unreadable' && (
          <p className="text-destructive">
            {t('payment.saleCash.unreadable', { currency: plan.problemCurrency })}
          </p>
        )}
        {plan.problem === 'notTaken' && (
          <p className="text-destructive">
            {t('payment.saleCash.notTaken', { currency: plan.problemCurrency })}
          </p>
        )}
        {plan.problem === 'decimals' && (
          <p className="text-destructive">{t('payment.saleCash.tooManyDecimals')}</p>
        )}
        {plan.problem === 'noRate' && <p className="text-destructive">{t('payment.saleCash.noRate')}</p>}
        {!plan.problem && plan.covered && (
          <p className="text-success">
            {t('payment.checkout.change', {
              amount: formatCurrency(plan.changeAmount, plan.changeCurrency),
            })}
          </p>
        )}
        {!plan.problem && !plan.covered && plan.tendered.length > 0 && (
          <p className="text-pos-muted">
            {t('payment.saleCash.stillDue', { amount: formatCurrency(plan.stillDue, drawerCurrency) })}
          </p>
        )}
      </div>
    </div>
  );
};

export default SaleCashPanel;
