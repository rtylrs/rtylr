import { latinDigits } from '../../../../shared/lib/decimalInput';

/** Marks an Arabic keyboard types. The thousands mark never carries a fraction. */
const ARABIC_DECIMAL = '\u066B';
const ARABIC_COMMA = '\u060C';

/** Words with the dots inside and after them, so a pasted "د.ك." leaves no decimal mark. */
const WORDS = /\p{L}[\p{L}\p{M}.]*/gu;

/** Everything a typed number is made of, so all other text can be dropped. */
const NOT_NUMERIC = /[^\d\u0660-\u0669\u06F0-\u06F9.,\u066B\u066C\u060C\-\s]/g;

/** The active locale's own decimal separator, read from Intl rather than guessed. */
export function decimalSeparator(locale: string): string {
  try {
    const part = new Intl.NumberFormat(locale).formatToParts(1.1).find((p) => p.type === 'decimal');
    // Amounts are shown with Latin digits, so Arabic never needs its own mark here.
    return !part || part.value === ARABIC_DECIMAL ? '.' : part.value;
  } catch {
    return '.';
  }
}

/** The mark as the reader takes it: the Arabic decimal mark is always the decimal point. */
function plainMark(ch: string, decimal: string): string {
  if (ch === ARABIC_DECIMAL) return decimal;
  return ch === ARABIC_COMMA ? ',' : ch;
}

/**
 * Keeps what an amount can be typed with: digits, one sign, and at most one of
 * each separator. A repeated `.` or `,` is dropped rather than stacked, so the
 * text left in the field always reads one way. Arabic digits and marks stay as
 * typed: swapping them under the cursor would move it.
 */
export function sanitiseAmount(raw: string, decimal: string): string {
  let out = '';
  let seenDot = false;
  let seenComma = false;
  const text = raw
    .replace(WORDS, '')
    .replace(/[\u2012\u2013\u2014\u2212]/g, '-')
    .replace(NOT_NUMERIC, '');
  for (const ch of text) {
    const mark = plainMark(ch, decimal);
    if (mark === '.') {
      if (seenDot) continue;
      seenDot = true;
    } else if (mark === ',') {
      if (seenComma) continue;
      seenComma = true;
    } else if (ch === '-' && out.trim() !== '') {
      continue;
    }
    out += ch;
  }
  return out;
}

/** The text with Latin digits, `.` and `,` only, and no Arabic thousands marks. */
function plainAmount(text: string, decimal: string): string {
  return latinDigits(text)
    .replace(/\u066C/g, '')
    .replace(/[\u066B\u060C]/g, (mark) => plainMark(mark, decimal));
}

/**
 * Reads the typed text as a decimal number.
 *
 * The locale's own separator is always the decimal point. The other one is a
 * decimal point only when it is not followed by exactly three digits, because
 * three digits after a separator is a thousands group, not a fraction. That is
 * what settles the two spellings both conventions share: "1.234" is one
 * thousand two hundred and thirty-four in de and 1.234 in en, and "12,5" is
 * twelve and a half rather than a hundred and twenty-five. Treating the
 * foreign separator as a group when it is not one is how "12,50" became 1250,
 * a hundred-fold overstatement of a real amount. No thousands group follows a
 * lone zero either, so "0,125" is an eighth. Spaces, including the
 * non-breaking and narrow ones a copy carries, group everywhere.
 */
export function amountToNumber(typed: string, decimal: string): number {
  const text = plainAmount(typed, decimal);
  const sign = text.startsWith('-') ? -1 : 1;
  const body = text.replace(/-/g, '').replace(/\s/g, '');
  if (body === '') return 0;
  const at = Math.max(body.lastIndexOf('.'), body.lastIndexOf(','));
  let whole = body;
  let fraction = '';
  if (at !== -1) {
    const isGrouping =
      body[at] !== decimal && /^\d{3}$/.test(body.slice(at + 1)) && !/^0?$/.test(body.slice(0, at));
    if (!isGrouping) {
      whole = body.slice(0, at);
      fraction = body.slice(at + 1);
    }
  }
  const n = Number(`${whole.replace(/[.,]/g, '')}.${fraction}`);
  return Number.isFinite(n) ? sign * n : 0;
}

/** Drops the text a number cannot hold, and leaves the rest for `readQuantity` to judge. */
export function sanitiseQuantity(raw: string): string {
  return raw.replace(NOT_NUMERIC, '');
}

/**
 * Reads a quantity or a rate, or undefined when the text is not one number.
 * These fields show a point in every language, so a point is always decimal.
 * A separator typed twice is refused: guessing at it could change the number
 * a thousand times over.
 */
export function readQuantity(typed: string, decimal: string): number | undefined {
  const text = plainAmount(typed, decimal);
  if (!/\d/.test(text) || /-/.test(text) || /([.,]).*\1/.test(text)) return undefined;
  const pointIsDecimal = text.includes('.') && !text.includes(',');
  return amountToNumber(text, pointIsDecimal ? '.' : decimal);
}
