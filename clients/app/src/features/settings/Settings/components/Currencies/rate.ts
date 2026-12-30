import { validateSetCurrencySettingsRequest } from '@voxire/voxie/hub/currency/v1/types';

/** A rate as the API takes it: up to 14 whole digits and 10 decimals. */
const RATE_PATTERN = /^[0-9]{1,14}$|^[0-9]{1,14}[.][0-9]{1,10}$/;

const ARABIC_INDIC = /[٠-٩]/g;
const EASTERN_ARABIC_INDIC = /[۰-۹]/g;
const SPACES = /[\s\u00a0\u202f]/g;
const ALLOWED = /^[0-9.,٫٬'’\s\u00a0\u202f]+$/;
const GROUPED_WHOLE = /^[0-9]{1,3}(g[0-9]{3})+$/;

function decimalSeparator(locale: string): string {
  return (
    new Intl.NumberFormat(locale).formatToParts(1.5).find((part) => part.type === 'decimal')
      ?.value ?? '.'
  );
}

function normalizeDigits(input: string): string {
  return input
    .replace(ARABIC_INDIC, (d) => String(d.charCodeAt(0) - 0x0660))
    .replace(EASTERN_ARABIC_INDIC, (d) => String(d.charCodeAt(0) - 0x06f0))
    .trim();
}

export function normalizeRateGap(input: string, locale: string): string | null {
  const digits = normalizeDigits(input);
  const comma = decimalSeparator(locale) === ',';
  if (comma && digits.includes('.')) return null;
  const registerRateGapPercent = comma ? digits.replace(',', '.') : digits.replace('٫', '.');
  return validateSetCurrencySettingsRequest({ registerRateGapPercent }).length
    ? null
    : registerRateGapPercent;
}

/**
 * Turns what a manager typed into the API's rate text, or null when it is not
 * a positive rate. Digits may be Latin or Arabic-Indic. The reader's language
 * decides what a comma means: a thousands separator in English ("90,000"), the
 * decimal point in French ("0,3075"). A separator in the wrong place is
 * refused rather than guessed, so "0,3075" in English never becomes 3075.
 */
export function normalizeRate(input: string, locale: string): string | null {
  const commaIsDecimal = decimalSeparator(locale) === ',';
  let text = normalizeDigits(input);
  if (!ALLOWED.test(text)) return null;
  // Mark the decimal point as "d" and every thousands separator as "g".
  text = text.replace(/٫/g, 'd');
  text = commaIsDecimal
    ? text.replace(/,/g, 'd').replace(/\./g, 'g')
    : text.replace(/\./g, 'd').replace(/,/g, 'g');
  text = text.replace(/[٬'’]/g, 'g').replace(SPACES, 'g');
  const [whole = '', fraction, extra] = text.split('d');
  if (extra !== undefined || (fraction ?? '').includes('g')) return null;
  if (whole.includes('g') && !GROUPED_WHOLE.test(whole)) return null;
  const digits = whole.replace(/g/g, '');
  const rate = fraction === undefined ? digits : `${digits}.${fraction}`;
  if (!RATE_PATTERN.test(rate)) return null;
  if (!/[1-9]/.test(rate)) return null;
  return rate;
}

/**
 * Shows a rate in the reader's locale without passing it through a float, so
 * every digit the API sent is kept: "89500" reads "89,500" in English and
 * "89 500" in French. The decimals use the locale's digits too.
 */
export function formatRate(rate: string, locale: string): string {
  const [whole, decimals] = rate.split('.');
  const format = new Intl.NumberFormat(locale, { useGrouping: true });
  const grouped = format.format(BigInt(whole || '0'));
  if (!decimals) return grouped;
  const separator = decimalSeparator(locale);
  const digits = decimals.replace(/[0-9]/g, (d) => format.format(Number(d)));
  return `${grouped}${separator}${digits}`;
}

/** `rate` times 10 to the power `places`, moved by hand so no digit is lost. */
function shiftDecimal(rate: string, places: number): string {
  const [whole, decimals = ''] = rate.split('.');
  const digits = decimals.padEnd(places, '0');
  const moved = `${whole}${digits.slice(0, places)}`.replace(/^0+(?=[0-9])/, '');
  const rest = digits.slice(places).replace(/0+$/, '');
  return rest ? `${moved}.${rest}` : moved;
}

/**
 * Says how a typed rate was understood, for one unit and for a hundred. In
 * French "89,500" is 89.5, and dropping the closing zeros shows it. "1,234"
 * looks the same read either way, so the second amount tells them apart:
 * "100 USD = 123,4 LBP" or "100 USD = 123 400 LBP".
 */
export function describeRate(rate: string, base: string, code: string, locale: string): string[] {
  return [0, 2].map(
    (places) =>
      `${formatRate(shiftDecimal('1', places), locale)} ${base} = ${formatRate(shiftDecimal(rate, places), locale)} ${code}`
  );
}

/** The currency's name in the reader's language, or the code if unknown. */
export function currencyName(code: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: 'currency' }).of(code) ?? code;
  } catch {
    return code;
  }
}
