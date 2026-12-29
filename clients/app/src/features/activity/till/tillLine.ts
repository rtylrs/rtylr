import {
  aboutText,
  eventText,
  lineSummary,
  namesChosenPerson,
  personLabel,
  personText,
  reasonText,
  recordRows,
  recordValueText,
  registerText,
  whoText,
  type HistoryLine,
  type HistoryWords,
  type LineSummary,
} from '@voxire/utils/pos-history';
import { formatMoney } from '../../../shared/lib/money';

/** The names a line's ids are shown by. */
export interface LineNames {
  locations: ReadonlyMap<string, string>;
  registers: ReadonlyMap<string, string>;
}

/** One line in words, for the list, the record, the file and the printed page alike. */
export interface TillLine {
  line: HistoryLine;
  summary: LineSummary;
  event: string;
  about: string | null;
  person: string;
  personLabel: string;
  /** The person where no label stands beside them. */
  listedPerson: string;
  /** Whether the person was only chosen on the till's screen, with no PIN accepted. */
  chosen: boolean;
  location: string;
  register: string | null;
  reason: string | null;
  /** The amount with its sign, below zero for money out. */
  amount: number | null;
  currency: string | null;
  marks: string[];
  record: { label: string; before: string | null; after: string }[];
}

// Subtracting two discounts leaves binary noise after the third decimal.
function signed(summary: LineSummary): number | null {
  if (summary.amount === null) return null;
  const size = Number(Math.abs(summary.amount).toFixed(3));
  if (summary.direction === 'out') return size === 0 ? 0 : -size;
  return summary.direction === 'in' ? size : Number(summary.amount.toFixed(3));
}

export function toTillLine(line: HistoryLine, names: LineNames, words: HistoryWords): TillLine {
  const summary = lineSummary(line);
  const reason = line.reason ?? summary.reason;
  return {
    line,
    summary,
    event: eventText(line, summary, words),
    about: aboutText(line, summary, words),
    person: whoText(line, words),
    listedPerson: personText(line, words),
    personLabel: personLabel(line, words),
    chosen: namesChosenPerson(line),
    location: line.locationId
      ? (names.locations.get(line.locationId) ??
        words.text('locationNumber', { id: line.locationId }))
      : words.text('wholeBusiness'),
    register: registerText(line, names.registers, words),
    reason: reason ? reasonText(line, reason, words) : null,
    amount: signed(summary),
    currency: summary.amount === null ? null : summary.currency,
    marks: summary.badges.map((badge) =>
      words.text(`badges.${badge}`, { currency: summary.currency ?? '' })
    ),
    // The reason stands on its own, so the record does not repeat it.
    record: recordRows(line)
      .filter((row) => row.field !== 'reason' || !reason)
      .map((row) => ({
        label: words.text(`fields.${row.field}`),
        before:
          row.before !== null && row.before !== row.after
            ? recordValueText(line, row.field, row.before, words)
            : null,
        after:
          row.after === null
            ? words.text('removed')
            : recordValueText(line, row.field, row.after, words),
      })),
  };
}

/** The amount as the reader sees it. Without a currency it stays a bare number. */
export function shownAmount({ amount, currency, summary }: TillLine): string | null {
  if (amount === null) return null;
  const size = Math.abs(amount);
  const text = currency ? formatMoney(size, currency) : String(size);
  if (summary.direction === 'out') return `\u2212${text}`;
  if (summary.direction === 'in') return `+${text}`;
  return amount < 0 ? `\u2212${text}` : text;
}
