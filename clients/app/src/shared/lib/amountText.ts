import { latinDigits } from './decimalInput';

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
 * Keeps what an amount can be typed with: digits, separators, spaces and one
 * leading sign. A separator typed again stays, because "1,500," and "1,500,0"
 * are steps on the way to "1,500,000". Dropping the second comma there saved
 * one and a half million as 1.5. Arabic digits and marks stay as typed:
 * swapping them under the cursor would move it.
 */
export function sanitiseAmount(raw: string): string {
  const text = raw
    .replace(WORDS, '')
    .replace(/[\u2012\u2013\u2014\u2212]/g, '-')
    .replace(NOT_NUMERIC, '');
  const sign = /^\s*-/.test(text) ? '-' : '';
  return sign + text.replace(/-/g, '');
}

/** The text with Latin digits, `.` and `,` only, and no Arabic thousands marks. */
function plainAmount(text: string, decimal: string): string {
  return latinDigits(text)
    .replace(/\u066C/g, '')
    .replace(/[\u066B\u060C]/g, (mark) => plainMark(mark, decimal));
}

const digitsOf = (text: string): string => text.replace(/\D/g, '');

/**
 * Leaves out the separators a slip of the key adds: one with nothing after it
 * yet, and one typed twice in a row. "1,234.56." is the amount before its last
 * point, and "1,,5" is "1,5".
 */
const withoutSlips = (body: string): string =>
  body.replace(/([.,])\1+/g, '$1').replace(/[.,]+$/, '');

/**
 * Where the fraction starts, or -1 when the whole text is one whole number.
 *
 * A separator that appears more than once is a thousands sign when a group of
 * three digits follows one of them, so every one of them only groups:
 * "1,500,000" is one and a half million everywhere. The other separator is the
 * decimal point when it comes after all of them, so "1.234.567,89" has 89
 * cents in every language. A repeated separator that fits neither is a slip,
 * as in "1.2.3", and its first use is the decimal point.
 */
function decimalAt(body: string, decimal: string): number {
  // No thousands group follows a lone zero, so "0,125" is an eighth.
  const startsWithZero = /^0?[.,]/.test(body);
  const commas = body.split(',').length - 1;
  const points = body.split('.').length - 1;
  if (commas > 1 !== points > 1) {
    const repeated = commas > 1 ? ',' : '.';
    const other = body.indexOf(repeated === ',' ? '.' : ',');
    if (other === -1) {
      const hasGroup = body
        .split(repeated)
        .slice(1)
        .some((part) => part.length >= 3);
      return hasGroup && !startsWithZero ? -1 : body.indexOf(repeated);
    }
    if (other > body.lastIndexOf(repeated)) return other;
  }
  // Only the first use of each counts here, so "1,234.5,6" is "1,234.56".
  const at = Math.max(body.indexOf('.'), body.indexOf(','));
  const isGrouping =
    !/^0?$/.test(body.slice(0, at)) &&
    body[at] !== decimal &&
    digitsOf(body.slice(at + 1)).length === 3;
  return isGrouping ? -1 : at;
}

/**
 * Reads the typed text as a decimal number.
 *
 * A separator that appears once is read by the locale. The locale's own
 * separator is always the decimal point. The other one is a decimal point only
 * when it is not followed by exactly three digits, because three digits after
 * a separator is a thousands group, not a fraction. That is what settles the
 * two spellings both conventions share: "1.234" is one thousand two hundred
 * and thirty-four in de and 1.234 in en, and "12,5" is twelve and a half
 * rather than a hundred and twenty-five. Treating the foreign separator as a
 * group when it is not one is how "12,50" became 1250, a hundred-fold
 * overstatement of a real amount. No thousands group follows a lone zero
 * either, so "0,125" is an eighth. Spaces, including the non-breaking and
 * narrow ones a copy carries, group everywhere.
 */
export function amountToNumber(typed: string, decimal: string): number {
  const text = plainAmount(typed, decimal);
  const sign = text.startsWith('-') ? -1 : 1;
  const body = withoutSlips(text.replace(/[-\s]/g, ''));
  if (body === '') return 0;
  const at = decimalAt(body, decimal);
  const whole = at === -1 ? body : body.slice(0, at);
  const fraction = at === -1 ? '' : body.slice(at + 1);
  const n = Number(`${digitsOf(whole)}.${digitsOf(fraction)}`);
  return Number.isFinite(n) ? sign * n : 0;
}

/**
 * Whether the field has to say how it read the text. Only digits, spaces and
 * the locale's own decimal point, with no more decimals than the currency has,
 * read the same to everyone. An Arabic thousands mark does too.
 */
export function needsReading(typed: string, decimal: string, decimals: number): boolean {
  const [whole, fraction = '', ...more] = plainAmount(typed, decimal)
    .replace(/[-\s]/g, '')
    .split(decimal);
  return more.length > 0 || fraction.length > decimals || /\D/.test(whole + fraction);
}

/** "1,234,567" and "1.234.567,89": a repeated separator with whole groups between. */
const COMPLETE_GROUPS = /^[1-9]\d{0,2}([.,])\d{3}(\1\d{3})+((?!\1)[.,]\d*)?$/;
const REPEATED = /([.,]).*\1/;
/** A space only groups thousands, so "2 5" is two numbers and "1 234.5" is one. */
const SPACED_GROUPS = /^[1-9]\d{0,2}(\s\d{3})+([.,]\d*)?$/;

/**
 * Reads a quantity or a rate, or undefined when the text is not one number.
 * These fields show a point in every language, so a point is always decimal.
 * Words may stand around the number, as in "5 kg", but text between digits is
 * refused: joining them would turn "2 x 5" into 25. So is a minus, and a
 * separator typed twice unless every group after it is complete. Guessing at
 * those could change the number many times over.
 */
export function readQuantity(typed: string, decimal: string): number | undefined {
  if (/[-\u2012\u2013\u2014\u2212]/.test(typed)) return undefined;
  const text = plainAmount(typed, decimal)
    // A word after the number goes with its dots, so "5 kg." is 5.
    .replace(/\p{L}[^\d]*$/u, '')
    .replace(/^[^\d.,]+|[^\d]+$/g, '');
  if (!/\d/.test(text) || /[^\d.,\s]/.test(text)) return undefined;
  if (/\s/.test(text) && !SPACED_GROUPS.test(text)) return undefined;
  if (REPEATED.test(text) && !COMPLETE_GROUPS.test(text)) return undefined;
  const pointIsDecimal = text.includes('.') && !text.includes(',');
  return amountToNumber(text, pointIsDecimal ? '.' : decimal);
}

/** A whole part as it may be typed: digits only, or complete groups of three. */
const WHOLE_PART = /^(\d*|[1-9]\d{0,2}([.,\s])\d{3}(\2\d{3})*)$/;
const ONE_COMMA_GROUP = /^[1-9]\d{0,2},\d{3}$/;

/**
 * Whether the text is one comma before exactly three digits in a language that
 * writes decimals with a comma: "1,500" is 1500 or one and a half there.
 */
export function readsTwoWays(typed: string, decimal: string): boolean {
  return decimal === ',' && ONE_COMMA_GROUP.test(plainAmount(typed, '.').trim());
}

/**
 * Reads an amount for a field that asks again when it is not sure: the plain
 * decimal text with exactly `decimals` decimals, or undefined. It never passes
 * the amount through a float. `decimal` is the language's own decimal mark.
 *
 * A lone point is always the decimal mark, so "1.500" has one decimal too many
 * for a field with two and is refused. A comma before three digits groups
 * thousands, so "1,500" is 1500, but a language that writes decimals with a
 * comma reads it two ways, and there it is refused. Any other comma is the
 * decimal mark: "8,50" is 8.50. A mark that neither groups nor starts the
 * decimals is refused too.
 */
export function readExactAmount(
  typed: string,
  decimals: number,
  decimal: string
): string | undefined {
  // An Arabic thousands mark groups as a space does, and has to group as well.
  const text = plainAmount(typed.replace(/\u066C/g, ' '), '.').trim();
  if (readsTwoWays(text, decimal)) return undefined;
  const at = decimalAt(text, '.');
  const whole = at === -1 ? text : text.slice(0, at);
  const fraction = at === -1 ? '' : text.slice(at + 1);
  if (!/\d/.test(text) || !WHOLE_PART.test(whole)) return undefined;
  if (!/^\d*$/.test(fraction) || fraction.length > decimals) return undefined;
  const units = digitsOf(whole).replace(/^0+(?=\d)/, '') || '0';
  return decimals === 0 ? units : `${units}.${fraction.padEnd(decimals, '0')}`;
}
