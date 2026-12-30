import React from 'react';
import { useTranslation } from 'react-i18next';
import { decimalSeparator, readQuantity } from '../../../../shared/lib/amountText';
import { inputStyle, invalidStyle } from '../lib/tokens';

interface QuantityInputProps {
  id?: string;
  /** Id of the element that names the field. */
  labelledBy?: string;
  value: number;
  onChange: (value: number) => void;
  /** What the up and down arrow keys add or take away. */
  step: number;
  /** Whether the line can hold this number. */
  accepts: (value: number) => boolean;
  disabled?: boolean;
  invalid?: boolean;
  /** Id of the message on what the field needs. */
  describedBy?: string;
}

/**
 * A plain number that can be cleared and typed over. While the text is empty or
 * not a number the line can hold, the caller keeps the number the field had
 * when it was entered, and leaving the field shows that number again: what is
 * saved is always what the field shows once it is left.
 *
 * It is a text field because `type="number"` drops Arabic digits unseen. The
 * role and the arrow keys are the ones a number field has.
 */
const QuantityInput: React.FC<QuantityInputProps> = ({
  id,
  labelledBy,
  value,
  onChange,
  step,
  accepts,
  disabled,
  invalid = false,
  describedBy,
}) => {
  const { i18n } = useTranslation('financeCommon');
  const locale = i18n?.resolvedLanguage || i18n?.language || 'en';
  const decimal = React.useMemo(() => decimalSeparator(locale), [locale]);
  const [draft, setDraft] = React.useState<{ text: string; before: number } | null>(null);

  const handle = (e: React.ChangeEvent<HTMLInputElement>) => {
    const text = e.target.value;
    const before = draft ? draft.before : value;
    setDraft({ text, before });
    const typed = readQuantity(text, decimal);
    const next = typed !== undefined && accepts(typed) ? typed : before;
    if (next !== value) onChange(next);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    // Steps of 0.1 add up to 11.299999999999999 without the rounding.
    const next = Number((value + (e.key === 'ArrowUp' ? step : -step)).toFixed(6));
    if (!accepts(next)) return;
    setDraft(null);
    onChange(next);
  };

  return (
    <input
      id={id}
      aria-labelledby={labelledBy}
      type="text"
      role="spinbutton"
      aria-valuenow={value}
      inputMode="decimal"
      autoComplete="off"
      value={draft ? draft.text : String(value)}
      onChange={handle}
      onKeyDown={handleKeyDown}
      onBlur={() => setDraft(null)}
      disabled={disabled}
      aria-invalid={invalid || undefined}
      aria-describedby={describedBy}
      style={{ ...inputStyle, ...(invalid ? invalidStyle : {}), textAlign: 'end' }}
    />
  );
};

export default QuantityInput;
