import { useTranslation } from 'react-i18next';
import { decimalSeparator, readExactAmount, readsTwoWays } from '../lib/amountText';

interface TypedNumberRules {
  /** How many decimals the number is kept with. */
  decimals: 0 | 2 | 3;
  /** The number the form was opened with. */
  saved?: number;
}

/** What was typed. An empty field has no value, which is not the same as 0. */
export type TypedNumber = { value: number | undefined } | { problem: string };

const UNCLEAR = {
  0: 'common.typedNumber.whole',
  2: 'common.typedNumber.twoDecimals',
  3: 'common.typedNumber.threeDecimals',
};

/**
 * Reads what was typed in a NumberField, or says why it is refused.
 *
 * A number that was not touched is read as it was. Emptying a field that held a
 * number may be a slip and is refused, so whoever means 0 types it.
 */
export function useTypedNumber(): (typed: string, rules: TypedNumberRules) => TypedNumber {
  const { t, i18n } = useTranslation();
  const decimal = decimalSeparator(i18n?.language ?? 'en');
  return (typed, { decimals, saved = 0 }) => {
    const text = typed.trim();
    if (text === '') {
      return saved !== 0 ? { problem: t('common.typedNumber.empty') } : { value: undefined };
    }
    if (text === String(saved)) return { value: saved };
    if (readsTwoWays(text, decimal)) return { problem: t('common.typedNumber.twoWays') };
    const read = readExactAmount(text, decimals, decimal);
    return read === undefined ? { problem: t(UNCLEAR[decimals]) } : { value: Number(read) };
  };
}
