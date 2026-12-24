// The server's exceptions to two decimals, from the ISO 4217 table. The browser
// has its own list, which gives the Iraqi dinar none.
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

/** How many decimals a currency's amounts carry, unless the server said so. */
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

/**
 * What a paid amount is worth at a rate, as the server works it out: divided
 * exactly and rounded half up to the currency's decimals. The amount has at
 * most three decimals, and the rate is a plain decimal above zero.
 */
export function valueAtRate(paid: number, rate: string, minorUnits: number): string {
  const [whole, fraction = ''] = rate.split('.');
  const thousandths = BigInt(paid.toFixed(3).replace('.', ''));
  const dividend = thousandths * BigInt(10) ** BigInt(fraction.length + minorUnits);
  const divisor = BigInt(1000) * BigInt(whole + fraction);
  const units = (BigInt(2) * dividend + divisor) / (BigInt(2) * divisor);
  if (minorUnits === 0) return units.toString();
  const digits = units.toString().padStart(minorUnits + 1, '0');
  return `${digits.slice(0, -minorUnits)}.${digits.slice(-minorUnits)}`;
}
