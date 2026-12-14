import { toLocalIso } from './dateUtils';

/** Words the user may type for today and tomorrow, beyond the English ones. */
export interface DueDateKeywords {
  today?: string;
  tomorrow?: string;
}

const ENGLISH_MONTHS = [
  'january',
  'february',
  'march',
  'april',
  'may',
  'june',
  'july',
  'august',
  'september',
  'october',
  'november',
  'december',
];

// Arabic-Indic and Eastern Arabic-Indic digits, so an Arabic keyboard can type
// a date without switching layouts.
function toLatinDigits(raw: string): string {
  return raw.replace(/[٠-٩۰-۹]/g, (d) => String((d.charCodeAt(0) & 0x0f) % 10));
}

function localMonthNames(locale: string | undefined): string[][] {
  const names: string[][] = ENGLISH_MONTHS.map((m) => [m]);
  if (!locale) return names;
  for (const month of ['long', 'short'] as const) {
    const formatter = new Intl.DateTimeFormat(locale, { month, timeZone: 'UTC' });
    for (let m = 0; m < 12; m++) {
      names[m].push(
        formatter
          .format(new Date(Date.UTC(2000, m, 1)))
          .toLowerCase()
          .replace(/\.$/, '')
      );
    }
  }
  return names;
}

/** 0-11 for a month name or a prefix of at least three letters of one, else -1. */
function monthFromName(word: string, locale: string | undefined): number {
  const w = word.toLowerCase().replace(/\.$/, '');
  if (w.length < 3) return -1;
  const names = localMonthNames(locale);
  const exact = names.findIndex((forms) => forms.includes(w));
  if (exact !== -1) return exact;
  const prefixed = names.filter((forms) => forms.some((f) => f.startsWith(w)));
  return prefixed.length === 1 ? names.indexOf(prefixed[0]) : -1;
}

function build(year: number, month: number, day: number): Date | null {
  const d = new Date(year, month, day);
  // Rejects 31/02 and the like, which Date would roll into the next month.
  return d.getFullYear() === year && d.getMonth() === month && d.getDate() === day ? d : null;
}

/**
 * Reads a typed due date and returns it as YYYY-MM-DD, or null when it cannot.
 *
 * Accepts 2026-12-20, 20/12, 20/12/2026, 20.12.26, 20 Dec, Dec 20, 20 December
 * 2027, today, tomorrow, +3 (days), +3d and +2w. Day comes before month, as it
 * does in every locale Flow ships. A date typed without a year that has already
 * passed this year means next year, since due dates point forward.
 */
export function parseDueDateInput(
  raw: string,
  today: Date = new Date(),
  locale?: string,
  keywords: DueDateKeywords = {},
  options: { allowPast?: boolean } = {}
): string | null {
  const text = toLatinDigits(raw).trim().toLowerCase().replace(/\s+/g, ' ');
  if (!text) return null;
  const base = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  const plus = (days: number): string => {
    const d = new Date(base);
    d.setDate(d.getDate() + days);
    return toLocalIso(d);
  };

  if (text === 'today' || text === keywords.today?.trim().toLowerCase()) return plus(0);
  if (text === 'tomorrow' || text === keywords.tomorrow?.trim().toLowerCase()) return plus(1);

  const relative = /^\+\s*(\d{1,3})\s*([dw])?$/.exec(text);
  if (relative) return plus(Number(relative[1]) * (relative[2] === 'w' ? 7 : 1));

  const iso = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(text);
  if (iso) {
    const d = build(Number(iso[1]), Number(iso[2]) - 1, Number(iso[3]));
    return d ? toLocalIso(d) : null;
  }

  let day: number;
  let month: number;
  let year: number | undefined;
  const numeric = /^(\d{1,2})[/.-](\d{1,2})(?:[/.-](\d{2}|\d{4}))?$/.exec(text);
  const dayFirst = /^(\d{1,2})\s+(\p{L}+\.?)(?:,?\s+(\d{4}))?$/u.exec(text);
  const monthFirst = /^(\p{L}+\.?)\s+(\d{1,2})(?:,?\s+(\d{4}))?$/u.exec(text);
  if (numeric) {
    day = Number(numeric[1]);
    month = Number(numeric[2]) - 1;
    if (numeric[3]) year = Number(numeric[3].length === 2 ? `20${numeric[3]}` : numeric[3]);
  } else if (dayFirst) {
    day = Number(dayFirst[1]);
    month = monthFromName(dayFirst[2], locale);
    if (dayFirst[3]) year = Number(dayFirst[3]);
  } else if (monthFirst) {
    day = Number(monthFirst[2]);
    month = monthFromName(monthFirst[1], locale);
    if (monthFirst[3]) year = Number(monthFirst[3]);
  } else {
    return null;
  }
  if (month < 0) return null;

  if (year !== undefined) {
    const d = build(year, month, day);
    return d ? toLocalIso(d) : null;
  }
  const thisYear = build(base.getFullYear(), month, day);
  // A picker that accepts past dates (a start date) takes the date as written;
  // one that refuses them reads a passed day as next year's.
  if (thisYear && (options.allowPast || thisYear >= base)) return toLocalIso(thisYear);
  const nextYear = build(base.getFullYear() + 1, month, day);
  return nextYear ? toLocalIso(nextYear) : null;
}
