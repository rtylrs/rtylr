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

/** The most decimals the server keeps on an amount. */
const MOST_DECIMALS = 3;

/**
 * An amount with every decimal it has. `formatCurrency` rounds to what the
 * currency is usually shown with, none for LBP, and rounded lines do not add
 * up to their balance.
 */
export function formatExactCurrency(amount: number, currency: string): string {
  const digits = getCurrencyFormatter(currency)?.resolvedOptions().maximumFractionDigits;
  if (digits === undefined || Number(amount.toFixed(digits)) === amount) {
    return formatCurrency(amount, currency);
  }
  return new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency,
    maximumFractionDigits: MOST_DECIMALS,
  }).format(amount);
}

export function formatPercent(pct: number, digits = 0): string {
  return `${(pct * 100).toFixed(digits)}%`;
}

/**
 * A locale for `language` that keeps the Latin digits POS uses for every
 * amount, or plain English when Intl does not know the language.
 */
function dateLocale(language: string): string {
  const locale = `${language}-u-nu-latn`;
  try {
    return Intl.DateTimeFormat.supportedLocalesOf(locale).length > 0 ? locale : 'en-US';
  } catch {
    return 'en-US';
  }
}

export function formatDate(iso: string, language: string): string {
  try {
    return new Date(iso).toLocaleString(dateLocale(language));
  } catch {
    return iso;
  }
}

export function formatTime(iso: string, language: string): string {
  try {
    return new Date(iso).toLocaleTimeString(dateLocale(language), {
      hour: '2-digit',
      minute: '2-digit',
    });
  } catch {
    return iso;
  }
}

/**
 * Hours and minutes in the cashier's language, with the Latin digits POS uses
 * for every amount. An unknown language falls back to English.
 */
export function formatClockTime(date: Date, language: string): string {
  return date.toLocaleTimeString(dateLocale(language), { hour: '2-digit', minute: '2-digit' });
}

export function formatShortDate(iso: string, language: string): string {
  try {
    return new Date(iso).toLocaleDateString(dateLocale(language));
  } catch {
    return iso;
  }
}

export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}
