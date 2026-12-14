/** A rate as the API takes it: up to 14 whole digits and 10 decimals. */
const RATE_PATTERN = /^[0-9]{1,14}$|^[0-9]{1,14}[.][0-9]{1,10}$/;

const ARABIC_INDIC = /[٠-٩]/g;
const EASTERN_ARABIC_INDIC = /[۰-۹]/g;

/**
 * Turns what a manager typed into the API's rate text, or null when it is not
 * a positive rate. Arabic-Indic digits, spaces and a decimal comma are
 * accepted, so the same entry works in every language.
 */
export function normalizeRate(input: string): string | null {
  const text = input
    .replace(ARABIC_INDIC, (d) => String(d.charCodeAt(0) - 0x0660))
    .replace(EASTERN_ARABIC_INDIC, (d) => String(d.charCodeAt(0) - 0x06f0))
    .replace(/[\s  ]/g, '')
    .replace('٫', '.')
    .replace(',', '.');
  if (!RATE_PATTERN.test(text)) return null;
  if (!/[1-9]/.test(text)) return null;
  return text;
}

/**
 * Shows a rate in the reader's locale without passing it through a float, so
 * every digit the API sent is kept: "89500" reads "89,500" in English and
 * "89 500" in French.
 */
export function formatRate(rate: string, locale: string): string {
  const [whole, decimals] = rate.split('.');
  const format = new Intl.NumberFormat(locale, { useGrouping: true });
  const grouped = format.format(BigInt(whole || '0'));
  if (!decimals) return grouped;
  const separator = format.formatToParts(1.5).find((part) => part.type === 'decimal')?.value ?? '.';
  return `${grouped}${separator}${decimals}`;
}

/** The currency's name in the reader's language, or the code if unknown. */
export function currencyName(code: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: 'currency' }).of(code) ?? code;
  } catch {
    return code;
  }
}

/** Every ISO 4217 code the browser knows, for the add list. */
export function knownCurrencyCodes(): string[] {
  const intl = Intl as typeof Intl & { supportedValuesOf?: (key: 'currency') => string[] };
  return intl.supportedValuesOf ? intl.supportedValuesOf('currency') : [];
}
