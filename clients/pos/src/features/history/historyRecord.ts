import type { HistoryLine } from './historyApi';

/**
 * The record fields a History line shows, in this order. Each has a label
 * under history.fields; anything else in a line's state stays out of view.
 * Amounts are shown with their currency.
 */
export const RECORD_FIELDS = [
  'type',
  'amount',
  'base_amount',
  'payment_method',
  'exchange_rate',
  'rate_flag',
  'reference_number',
  'receipt_name',
  'description',
  'reason',
  'review_status',
] as const;

export type RecordField = (typeof RECORD_FIELDS)[number];

/** Fields that store a code rather than words, with the codes the server writes. */
const CODED_VALUES: Partial<Record<RecordField, readonly string[]>> = {
  type: ['drop', 'cash_in', 'cash_out'],
  payment_method: ['cash', 'card', 'online', 'split'],
  review_status: ['none', 'pending'],
  rate_flag: ['gap', 'no_server_rate'],
};

/** The i18n key that names a stored code, or null when the value is shown as it is. */
export function valueKey(field: RecordField, value: string): string | null {
  return CODED_VALUES[field]?.includes(value) ? `history.values.${field}.${value}` : null;
}

export interface RecordRow {
  field: RecordField;
  /** The value before the change, or null for a new record. */
  before: string | null;
  /** The value after the change, or null when it was removed. */
  after: string | null;
}

function text(state: Record<string, unknown> | null, field: RecordField): string | null {
  if (!state) return null;
  const value = state[field];
  if (value === null || value === undefined || value === '') return null;
  if (typeof value !== 'string' && typeof value !== 'number' && typeof value !== 'boolean')
    return null;
  const shown = String(value);
  if (field === 'amount' && typeof state.currency === 'string') return `${shown} ${state.currency}`;
  if (field === 'base_amount' && typeof state.base_currency === 'string')
    return `${shown} ${state.base_currency}`;
  return shown;
}

/** The fields of the line's record, as it was and as it became. */
export function recordRows(line: Pick<HistoryLine, 'before' | 'after'>): RecordRow[] {
  const rows: RecordRow[] = [];
  for (const field of RECORD_FIELDS) {
    const before = text(line.before, field);
    const after = text(line.after, field);
    if (before === null && after === null) continue;
    rows.push({ field, before: line.before ? before : null, after });
  }
  return rows;
}
