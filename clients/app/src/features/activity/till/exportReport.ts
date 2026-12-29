import type { HistoryWords } from '@voxire/utils/pos-history';
import { buildCsv } from '../../../shared/lib/csv';
import type { TillLine } from './tillLine';

/** What an export holds, for the file and the printed page alike. */
export interface ExportReport {
  title: string;
  /** The days, the filters and when it was made. */
  facts: string[];
  /** Says that older lines are missing, or null when every line is here. */
  incomplete: string | null;
  /** Why the amounts must not be added up. */
  eventsNote: string;
  timeZone: string;
  lines: TillLine[];
}

const pad = (part: number): string => String(part).padStart(2, '0');

/** A local time a spreadsheet sorts and reads as a date. */
export function sheetTime(iso: string): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return iso;
  const day = [at.getFullYear(), at.getMonth() + 1, at.getDate()].map(pad).join('-');
  return `${day} ${[at.getHours(), at.getMinutes(), at.getSeconds()].map(pad).join(':')}`;
}

/** Who the line names. A person nobody proved it was is marked, since a file leaves the screen. */
export function exportedPerson(line: TillLine, words: HistoryWords): string {
  return line.chosen ? words.text('export.chosen', { name: line.person }) : line.listedPerson;
}

/** The record's fields in one cell. */
export function recordText(line: TillLine, words: HistoryWords): string {
  return line.record
    .map(({ label, before, after }) =>
      before === null
        ? `${label}: ${after}`
        : words.text('export.changedField', { field: label, before, after })
    )
    .join('; ');
}

const COLUMNS = [
  'line',
  'time',
  'location',
  'register',
  'person',
  'event',
  'about',
  'amount',
  'currency',
  'reason',
  'note',
  'marks',
  'corrects',
  'madeAt',
  'record',
  'code',
] as const;

/**
 * The spreadsheet. It holds only what the screen shows, and the code of each
 * event, which stays the same in every language. Amounts are plain numbers
 * beside their own currency, and there is no total.
 */
export function buildReportCsv(report: ExportReport, words: HistoryWords): string {
  const cut = report.incomplete === null ? [] : [[report.incomplete]];
  const time = (iso: string): string => sheetTime(iso);
  return buildCsv([
    ...cut,
    [report.title],
    ...report.facts.map((fact) => [fact]),
    [report.eventsNote],
    [''],
    COLUMNS.map((column) =>
      column === 'time' || column === 'madeAt'
        ? `${words.text(`export.columns.${column}`)} (${report.timeZone})`
        : words.text(`export.columns.${column}`)
    ),
    ...report.lines.map((line) => [
      line.line.id,
      time(line.line.createdAt),
      line.location,
      line.register,
      exportedPerson(line, words),
      line.event,
      line.about,
      line.amount,
      line.currency,
      line.reason,
      line.line.note,
      line.marks.join(words.text('listSeparator')),
      line.line.correctsId,
      line.summary.madeAt ? time(line.summary.madeAt) : null,
      recordText(line, words),
      line.line.action,
    ]),
    ...cut,
  ]);
}
