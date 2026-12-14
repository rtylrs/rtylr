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

/** A mark shown on a History line when the record needs attention or differs from usual. */
export type LineBadge = 'rate' | 'receipt' | 'foreign';

/** What a History line says in the list, read from its record. */
export interface LineSummary {
  /** The entry type code (drop, cash_in, cash_out) when the record has one. */
  type: string | null;
  description: string | null;
  /** The reason given with the record itself, such as a Register entry's. */
  reason: string | null;
  receiptName: string | null;
  /** The amount in its own currency, or null when the record has none. */
  amount: number | null;
  currency: string | null;
  /** Money into the drawer, out of it, or neither. */
  direction: 'in' | 'out' | null;
  badges: LineBadge[];
}

const OUT_TYPES = new Set(['cash_out', 'drop']);

function word(state: Record<string, unknown>, key: string): string | null {
  const value = state[key];
  return typeof value === 'string' && value.trim() !== '' ? value.trim() : null;
}

/** Summarise a line from its record as it became, or as it was when it was removed. */
export function lineSummary(line: Pick<HistoryLine, 'action' | 'before' | 'after'>): LineSummary {
  const state = line.after ?? line.before ?? {};
  const type = word(state, 'type');
  const rawAmount = state.amount;
  const parsed =
    typeof rawAmount === 'number'
      ? rawAmount
      : typeof rawAmount === 'string'
        ? Number(rawAmount)
        : NaN;
  const amount = Number.isFinite(parsed) ? parsed : null;
  const currency = word(state, 'currency');
  const baseCurrency = word(state, 'base_currency');
  const direction = type === 'cash_in' ? 'in' : type && OUT_TYPES.has(type) ? 'out' : null;

  const badges: LineBadge[] = [];
  if (word(state, 'rate_flag') !== null) badges.push('rate');
  if (word(state, 'attachment_url') !== null || line.action === 'register.entry.receipt_attached')
    badges.push('receipt');
  if (currency !== null && baseCurrency !== null && currency !== baseCurrency)
    badges.push('foreign');

  return {
    type,
    description: word(state, 'description'),
    reason: word(state, 'reason'),
    receiptName: word(state, 'receipt_name'),
    amount,
    currency,
    direction,
    badges,
  };
}
