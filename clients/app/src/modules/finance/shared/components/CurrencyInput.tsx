import React from 'react';
import { Trans, useTranslation } from 'react-i18next';
import {
  formatMoney,
  fractionDigitsForCurrency,
  getCurrencySymbol,
  type Currency,
} from '../lib/money';
import { majorToMinor, minorToMajor } from '../utils/money';
import { useSettings } from '../lib/settings';
import { inputStyle, invalidStyle } from '../lib/tokens';
import {
  amountToNumber,
  decimalSeparator,
  needsReading,
  sanitiseAmount,
} from '../../../../shared/lib/amountText';

interface CurrencyInputProps {
  id?: string;
  /** Id of the element that names the field. */
  labelledBy?: string;
  /** Id of a message about the field, read out before how the amount was read. */
  describedBy?: string;
  invalid?: boolean;
  value: number | string;
  onChange: (val: number) => void;
  currency?: Currency;
  placeholder?: string;
  disabled?: boolean;
  style?: React.CSSProperties;
}

/** Room for the symbol: a sign fits in 28px, a code such as KWD needs more per letter. */
const symbolRoom = (symbol: string): number => (symbol.length === 1 ? 28 : 18 + symbol.length * 11);

const CurrencyInput: React.FC<CurrencyInputProps> = ({
  id,
  labelledBy,
  describedBy,
  invalid,
  value,
  onChange,
  currency,
  placeholder = '0.00',
  disabled,
  style,
}) => {
  const { t, i18n } = useTranslation('financeCommon');
  const locale = i18n?.resolvedLanguage || i18n?.language || 'en';
  const decimal = React.useMemo(() => decimalSeparator(locale), [locale]);
  const settingsCurrency = useSettings((s) => s.currency);
  const c = currency ?? settingsCurrency;
  const symbol = getCurrencySymbol(c);
  // While the operator is typing, show the raw text. Rendering the parsed
  // number straight back deleted a trailing separator ("1." -> 1 -> "1"), so
  // typing "1.50" became 15 -> 150. The draft is dropped on blur, when the
  // normalised value from the prop is shown again.
  const [draft, setDraft] = React.useState<string | null>(null);
  // The amount read from text such as "1,234", which people write for two
  // different numbers. It stays written out after the field is left: taking it
  // away then would move the button being pressed from under the finger.
  const [read, setRead] = React.useState<number | null>(null);
  const readingId = React.useId();

  const handle = (e: React.ChangeEvent<HTMLInputElement>) => {
    const raw = sanitiseAmount(e.target.value);
    const minor = majorToMinor(amountToNumber(raw, decimal), c);
    setDraft(raw);
    setRead(needsReading(raw, decimal, fractionDigitsForCurrency(c)) ? minor : null);
    onChange(minor);
  };

  // Written with the locale's own decimal mark, so editing it reads the same
  // number back: "12.345" would be twelve thousand to a French reader.
  const formatted = value === 0 ? '' : String(minorToMajor(Number(value), c)).replace('.', decimal);

  return (
    <div style={{ width: '100%' }}>
      <div style={{ position: 'relative', width: '100%' }}>
        <span
          style={{
            position: 'absolute',
            insetInlineStart: 12,
            top: '50%',
            transform: 'translateY(-50%)',
            fontSize: 13,
            color: 'var(--hub-text-dim)',
            pointerEvents: 'none',
            fontWeight: 600,
          }}
        >
          {symbol}
        </span>
        <input
          id={id}
          aria-labelledby={labelledBy}
          aria-describedby={describedBy ? `${describedBy} ${readingId}` : readingId}
          aria-invalid={invalid || undefined}
          type="text"
          inputMode="decimal"
          value={draft ?? formatted}
          onChange={handle}
          onBlur={() => setDraft(null)}
          placeholder={placeholder}
          disabled={disabled}
          style={{
            ...inputStyle,
            paddingInlineStart: symbolRoom(symbol),
            fontVariantNumeric: 'tabular-nums',
            ...(invalid && invalidStyle),
            ...style,
          }}
        />
      </div>
      <div
        id={readingId}
        aria-live="polite"
        style={{ fontSize: 12, lineHeight: 1.4, color: 'var(--hub-text-muted)' }}
      >
        {read !== null && read === Number(value) && (
          <Trans
            t={t}
            i18nKey="financeCommon.amountRead"
            values={{ amount: formatMoney(minorToMajor(read, c), c) }}
            components={{ amount: <bdi dir="ltr" /> }}
          />
        )}
      </div>
    </div>
  );
};

export default CurrencyInput;
