// Shared formatters for prices, currency, dates, and percentages.

// Intl.NumberFormat construction is expensive; cache one instance per
// currency instead of rebuilding it on every formatted price.
const currencyFormatters = new Map<string, Intl.NumberFormat>();

function getCurrencyFormatter(currency: string): Intl.NumberFormat | null {
  let formatter = currencyFormatters.get(currency);
  if (formatter === undefined) {
    try {
      formatter = new Intl.NumberFormat('en-US', { style: 'currency', currency });
      currencyFormatters.set(currency, formatter);
    } catch {
      return null;
    }
  }
  return formatter;
}

export function formatCurrency(amount: number, currency = 'USD'): string {
  const formatter = getCurrencyFormatter(currency);
  if (formatter) return formatter.format(amount);
  return `$${amount.toFixed(2)}`;
}

export function formatPercent(pct: number, digits = 0): string {
  return `${(pct * 100).toFixed(digits)}%`;
}

export function formatDate(iso: string): string {
  try {
    return new Date(iso).toLocaleString();
  } catch {
    return iso;
  }
}

export function formatTime(iso: string): string {
  try {
    return new Date(iso).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  } catch {
    return iso;
  }
}

/**
 * Hours and minutes in the cashier's language, with the Latin digits POS uses
 * for every amount. An unknown language falls back to English.
 */
export function formatClockTime(date: Date, language: string): string {
  const options: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit' };
  try {
    return date.toLocaleTimeString(`${language}-u-nu-latn`, options);
  } catch {
    return date.toLocaleTimeString('en-US', options);
  }
}

export function formatShortDate(iso: string): string {
  try {
    return new Date(iso).toLocaleDateString();
  } catch {
    return iso;
  }
}

export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}
