import type { HistoryLine, StaffMember } from './historyApi';

/**
 * The record fields a History line shows, in this order. Each has a label
 * under history.fields; anything else in a line's state stays out of view.
 * Amounts are shown with their currency.
 */
export const RECORD_FIELDS = [
  'type',
  'swap_out',
  'swap_in',
  'expected',
  'counted',
  'difference',
  'amount',
  'base_amount',
  'payment_method',
  'exchange_rate',
  'server_exchange_rate',
  'gap_percent',
  'rate_flag',
  'flag',
  'reference_number',
  'receipt_name',
  'description',
  'reason',
  'review_status',
] as const;

export type RecordField = (typeof RECORD_FIELDS)[number];

/** Fields that store a code rather than words, with the codes the server writes. */
const CODED_VALUES: Partial<Record<RecordField, readonly string[]>> = {
  type: ['drop', 'cash_in', 'cash_out', 'swap_out', 'swap_in'],
  payment_method: ['cash', 'card', 'online', 'split'],
  review_status: ['none', 'pending'],
  rate_flag: ['gap', 'no_server_rate'],
  flag: ['gap', 'no_server_rate'],
};

/** Where a field's codes are named: a flagged rate's line stores its flag as `flag`. */
function codeNamespace(field: RecordField): RecordField {
  return field === 'flag' ? 'rate_flag' : field;
}

/** The i18n key that names a stored code, or null when the value is shown as it is. */
export function valueKey(field: RecordField, value: string): string | null {
  return CODED_VALUES[field]?.includes(value)
    ? `history.values.${codeNamespace(field)}.${value}`
    : null;
}

export interface RecordRow {
  field: RecordField;
  /** The value before the change, or null for a new record. */
  before: string | null;
  /** The value after the change, or null when it was removed. */
  after: string | null;
}

/** A swap leg, as "100.00 USD": a swap's line stores the two legs as `out` and `in`. */
function swapLeg(state: Record<string, unknown>, side: 'out' | 'in'): string | null {
  const leg = state[side];
  if (typeof leg !== 'object' || leg === null) return null;
  const amount = (leg as Record<string, unknown>).amount;
  const currency = (leg as Record<string, unknown>).currency;
  if (typeof amount !== 'string' || amount === '') return null;
  return typeof currency === 'string' ? `${amount} ${currency}` : amount;
}

const COUNT_FIELDS: ReadonlySet<RecordField> = new Set(['expected', 'counted', 'difference']);

function text(state: Record<string, unknown> | null, field: RecordField): string | null {
  if (!state) return null;
  if (field === 'swap_out') return swapLeg(state, 'out');
  if (field === 'swap_in') return swapLeg(state, 'in');
  const value = state[field];
  if (value === null || value === undefined || value === '') return null;
  if (typeof value !== 'string' && typeof value !== 'number' && typeof value !== 'boolean')
    return null;
  const shown = String(value);
  if (field === 'gap_percent') return `${shown}%`;
  if (COUNT_FIELDS.has(field) && typeof state.currency === 'string')
    return `${shown} ${state.currency}`;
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
  /** A currency swap's two legs, as "100.00 USD". */
  swap: { out: string; in: string } | null;
  /** A close count in its currency: what was expected and what was counted, if anything. */
  closeCount: { expected: string; counted: string | null } | null;
  badges: LineBadge[];
}

const OUT_TYPES = new Set(['cash_out', 'drop', 'swap_out']);
const IN_TYPES = new Set(['cash_in', 'swap_in']);

function word(state: Record<string, unknown>, key: string): string | null {
  const value = state[key];
  return typeof value === 'string' && value.trim() !== '' ? value.trim() : null;
}

/** Summarise a line from its record as it became, or as it was when it was removed. */
export function lineSummary(line: Pick<HistoryLine, 'action' | 'before' | 'after'>): LineSummary {
  const state = line.after ?? line.before ?? {};
  const type = word(state, 'type');
  const closing = line.action === 'session.close.counted';
  const rawAmount = closing ? state.difference : state.amount;
  const parsed =
    typeof rawAmount === 'number'
      ? rawAmount
      : typeof rawAmount === 'string'
        ? Number(rawAmount)
        : NaN;
  const amount = Number.isFinite(parsed) ? parsed : null;
  const currency = word(state, 'currency');
  const baseCurrency = word(state, 'base_currency');
  const swapOut = swapLeg(state, 'out');
  const swapIn = swapLeg(state, 'in');
  const expected = word(state, 'expected');
  // A close count's amount is how far the count is from what was expected.
  const direction = closing
    ? amount !== null && amount < 0
      ? 'out'
      : amount !== null && amount > 0
        ? 'in'
        : null
    : type && IN_TYPES.has(type)
      ? 'in'
      : type && OUT_TYPES.has(type)
        ? 'out'
        : null;

  const badges: LineBadge[] = [];
  if (word(state, 'rate_flag') !== null || word(state, 'flag') !== null) badges.push('rate');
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
    swap: swapOut !== null && swapIn !== null ? { out: swapOut, in: swapIn } : null,
    closeCount: closing && expected !== null ? { expected, counted: word(state, 'counted') } : null,
    badges,
  };
}

/** A line's reason in words: a flagged rate's line gives its flag code as the reason. */
export function reasonKey(line: Pick<HistoryLine, 'action'>, reason: string): string | null {
  return line.action === 'register.entry.rate_flagged' ? valueKey('rate_flag', reason) : null;
}

/**
 * Add the people named on History lines to those already known, so the person
 * filter still offers them when the staff list cannot be read.
 */
export function withPeopleFrom(
  known: StaffMember[],
  lines: Pick<HistoryLine, 'employeeId' | 'employeeName'>[]
): StaffMember[] {
  const ids = new Set(known.map((member) => member.userId));
  const added: StaffMember[] = [];
  for (const line of lines) {
    if (!line.employeeName || ids.has(line.employeeId)) continue;
    ids.add(line.employeeId);
    added.push({ userId: line.employeeId, name: line.employeeName });
  }
  return added.length === 0 ? known : [...known, ...added];
}
