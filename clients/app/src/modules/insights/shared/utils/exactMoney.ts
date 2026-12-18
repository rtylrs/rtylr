/** Exact string-based decimal formatting for multi-currency register reports. */

export interface ExactCurrencyAmount {
  currency: string;
  amount: string;
  minorUnits: number;
}

const THREE_DECIMAL_CURRENCIES = new Set(['BHD', 'IQD', 'JOD', 'KWD', 'LYD', 'OMR', 'TND']);
const ZERO_DECIMAL_CURRENCIES = new Set([
  'BIF',
  'CLP',
  'DJF',
  'GNF',
  'ISK',
  'JPY',
  'KMF',
  'KRW',
  'PYG',
  'RWF',
  'UGX',
  'VND',
  'VUV',
  'XAF',
  'XOF',
  'XPF',
]);

export function resolveMinorUnits(currencyCode: string, minorUnits?: number): number {
  if (
    typeof minorUnits === 'number' &&
    Number.isInteger(minorUnits) &&
    minorUnits >= 0 &&
    minorUnits <= 3
  ) {
    return minorUnits;
  }
  const code = currencyCode.trim().toUpperCase();
  if (THREE_DECIMAL_CURRENCIES.has(code)) return 3;
  if (ZERO_DECIMAL_CURRENCIES.has(code)) return 0;
  return 2;
}

function groupDigits(whole: string, separator: string): string {
  const digits = whole.replace(/^0+(?=\d)/, '') || '0';
  const parts: string[] = [];
  for (let i = digits.length; i > 0; i -= 3) {
    parts.push(digits.slice(Math.max(0, i - 3), i));
  }
  return parts.reverse().join(separator);
}

/**
 * Formats an exact decimal string with locale separators without converting
 * through floating point, preserving 3 decimals for KWD, BHD, OMR and JOD.
 */
export function formatExactCurrencyAmount(
  amount: string,
  currencyCode: string,
  minorUnits?: number,
  language = 'en'
): string {
  const code = currencyCode.trim().toUpperCase();
  const digits = resolveMinorUnits(code, minorUnits);
  const trimmed = amount.trim();
  const isNegative = trimmed.startsWith('-');
  const unsigned = trimmed.replace(/^[-+]/, '');

  const match = /^(\d+)(?:\.(\d+))?$/.exec(unsigned);
  if (!match) {
    return code ? `${code} ${trimmed}` : trimmed;
  }

  const wholePart = match[1];
  const fracPart = match[2] ?? '';
  const lang = language.toLowerCase().split('-')[0];
  const thousandsSep = lang === 'fr' ? '\u202f' : ',';
  const decimalSep = lang === 'fr' ? ',' : '.';

  const groupedWhole = groupDigits(wholePart, thousandsSep);
  let formattedNumber = groupedWhole;
  if (digits > 0) {
    const paddedFrac = fracPart.padEnd(digits, '0').slice(0, digits);
    formattedNumber = `${groupedWhole}${decimalSep}${paddedFrac}`;
  }
  const signed =
    isNegative && !/^0+$/.test(wholePart + fracPart) ? `-${formattedNumber}` : formattedNumber;

  if (!code) return signed;
  if (lang === 'fr') {
    return `${signed}\u00a0${code}`;
  }
  return `${code} ${signed}`;
}

/** Turns an unknown future snake_case/kebab-case movement type into readable text. */
export function formatUnknownRegisterType(rawType: string): string {
  const cleaned = rawType.trim().replace(/[_-]+/g, ' ').replace(/\s+/g, ' ');
  if (!cleaned) return '';
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}
