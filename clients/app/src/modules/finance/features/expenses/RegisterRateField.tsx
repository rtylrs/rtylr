import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React from 'react';
import { useTranslation } from 'react-i18next';
import { resolveMinorUnits, valueAtRate } from '../../../../shared/lib/minorUnits';
import { inputStyle, labelStyle } from '../../shared/lib/tokens';
import { formatExact, isolateLtr } from './expenseDisplay';
import { parseRate } from './registerRate';

interface RegisterRateFieldProps {
  id: string;
  value: string;
  onChange: (typed: string) => void;
  /** What left the drawer, in `currency`. */
  paid: number;
  currency: string;
  baseCurrency: string;
  showProblem: boolean;
  /** Whether to say what the expense is worth at the typed rate. */
  showValue: boolean;
}

/** The rate a till expense in another currency is valued at. */
const RegisterRateField: React.FC<RegisterRateFieldProps> = ({
  id,
  value,
  onChange,
  paid,
  currency,
  baseCurrency,
  showProblem,
  showValue,
}) => {
  const { t } = useTranslation('financeCommon');
  const rate = parseRate(value);
  return (
    <div>
      <GuideBeside guide="finance.expense.rate" className="gap-4 pe-5 min-h-11">
        <label style={labelStyle} htmlFor={id}>
          {t('financeExpenses.register.rateLabel', { base: baseCurrency, currency })}
        </label>
      </GuideBeside>
      <input
        id={id}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        inputMode="decimal"
        dir="ltr"
        autoComplete="off"
        style={{ ...inputStyle, marginTop: 6 }}
        {...(showProblem && { 'aria-invalid': true, 'aria-describedby': `${id}-problem` })}
      />
      {showProblem ? (
        <p
          id={`${id}-problem`}
          role="alert"
          style={{ margin: '4px 0 0', fontSize: 12, color: 'var(--finance-danger)' }}
        >
          {t('financeExpenses.reviewRefused.invalidRate')}
        </p>
      ) : (
        rate !== undefined &&
        showValue && (
          <p style={{ margin: '4px 0 0', fontSize: 12, color: 'var(--hub-text-dim)' }}>
            {t('financeExpenses.register.valuePreview', {
              value: isolateLtr(
                formatExact(
                  Number(valueAtRate(paid, rate, resolveMinorUnits(baseCurrency))),
                  baseCurrency
                )
              ),
            })}
          </p>
        )
      )}
    </div>
  );
};

export default RegisterRateField;
