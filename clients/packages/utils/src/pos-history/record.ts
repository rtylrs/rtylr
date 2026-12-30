import type { HistoryLine } from './line';

/** Somebody the History can be narrowed to. */
export interface StaffMember {
  userId: string;
  name: string;
}

/**
 * The record fields a History line shows, in this order. Each has a label
 * under the app's `fields`; anything else in a line's state stays out of view.
 * Amounts are shown with their currency.
 */
export const RECORD_FIELDS = [
  'rule',
  'void_count',
  'type',
  'swap_out',
  'swap_in',
  'expected',
  'counted',
  'difference',
  'amount',
  'cash_amount',
  'session_id',
  'base_amount',
  'payment_method',
  'exchange_rate',
  'server_exchange_rate',
  'gap_percent',
  'rate_flag',
  'flag',
  'category',
  'supplier_name',
  'reference_number',
  'receipt_name',
  'description',
  'reason',
  'review_status',
  'without_pin',
  'order_number',
  'name',
  'quantity',
  'staff_name',
  'staff_state',
  'actor_state',
  'claimed_by',
  'use_kind',
  'made_by',
  'made_by_state',
  'entry_made_at',
  'discarded_at',
  'refusal',
  'entry_state',
  'product_state',
  'stock_state',
  'cost',
  'cost_state',
  'status',
  'table_name',
  'driver_name',
  'total',
  'discount_type',
  'discount_value',
  'discount_amount',
  'approval',
  'person',
  'register_name',
  'settings',
  'ended',
  'made_at',
] as const;

export type RecordField = (typeof RECORD_FIELDS)[number];

/** Fields that store a code rather than words, with the codes the server writes. */
export const CODED_VALUES: Partial<Record<RecordField, readonly string[]>> = {
  rule: ['voids', 'short_close', 'edit_after_close'],
  type: [
    'drop',
    'cash_in',
    'cash_out',
    'expense',
    'swap_out',
    'swap_in',
    'customer_payment',
    'customer_deposit',
    'delivery_on_account',
  ],
  payment_method: ['cash', 'card', 'online', 'split', 'on_account'],
  review_status: ['none', 'pending', 'approved', 'rejected', 'settled', 'written_off', 'voided'],
  without_pin: ['true'],
  rate_flag: ['gap', 'no_server_rate'],
  flag: ['gap', 'no_server_rate'],
  status: [
    'pending',
    'confirmed',
    'preparing',
    'ready',
    'served',
    'paid',
    'cancelled',
    'refunded',
    'voided',
    'held',
  ],
  discount_type: ['percentage', 'fixed'],
  approval: ['approved', 'override'],
  staff_state: ['left'],
  actor_state: ['left', 'unproven'],
  use_kind: ['waste', 'staff_meal', 'used_in_service'],
  made_by_state: ['told'],
  entry_state: ['recorded'],
  product_state: ['inactive'],
  stock_state: ['below_zero', 'not_counted'],
  cost_state: ['partial', 'none', 'other_currency'],
  ended: ['expired'],
};

/** Where a field's codes are named: a flagged rate's line stores its flag as `flag`. */
function codeNamespace(field: RecordField): RecordField {
  return field === 'flag' ? 'rate_flag' : field;
}

/** The key, under the app's History strings, that names a stored code, or null when the value is shown as it is. */
export function valueKey(field: RecordField, value: string): string | null {
  return CODED_VALUES[field]?.includes(value) ? `values.${codeNamespace(field)}.${value}` : null;
}

/** The settings a line can name. */
export const NAMED_SETTINGS = [
  'business_profile',
  'theme',
  'receipt_footer',
  'tables',
  'kitchen_display',
  'modifiers',
  'combos',
  'tips',
  'gift_cards',
  'customers',
  'inventory',
  'cash_drawer',
  'register_types',
  'tab_term_days',
  'register_reviewers',
  'register_flag_limits',
] as const;
export type NamedSetting = (typeof NAMED_SETTINGS)[number] | 'other';

/** The settings a line says changed. One this app does not know is `other`. */
export function changedSettings(state: Record<string, unknown> | null): NamedSetting[] {
  if (!Array.isArray(state?.settings)) return [];
  const names = state.settings.filter((name): name is string => typeof name === 'string');
  return [
    ...new Set(names.map((name) => NAMED_SETTINGS.find((known) => known === name) ?? 'other')),
  ];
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
  if (field === 'settings') return changedSettings(state).join(' ') || null;
  if (field === 'without_pin' && state.without_pin !== true) return null;
  const value = state[field];
  if (value === null || value === undefined || value === '') return null;
  if (typeof value !== 'string' && typeof value !== 'number' && typeof value !== 'boolean')
    return null;
  const shown = String(value);
  // A full cost speaks for itself; anything less is said in words.
  if (field === 'cost_state' && shown === 'full') return null;
  if (field === 'cost' && typeof state.cost_currency === 'string') return `${shown} ${state.cost_currency}`;
  if (field === 'gap_percent') return `${shown}%`;
  if (COUNT_FIELDS.has(field) && typeof state.currency === 'string')
    return `${shown} ${state.currency}`;
  if ((field === 'amount' || field === 'cash_amount') && typeof state.currency === 'string') return `${shown} ${state.currency}`;
  if (field === 'base_amount' && typeof state.base_currency === 'string')
    return `${shown} ${state.base_currency}`;
  return shown;
}

/**
 * The fields of the line's record, as it was and as it became. When the server
 * could not read the order again after its action, the state it kept is marked
 * partial: a field missing from it is unknown, so it is left out rather than
 * shown as removed.
 */
export function recordRows(line: Pick<HistoryLine, 'before' | 'after'>): RecordRow[] {
  const partial = line.after?.partial === true;
  const rows: RecordRow[] = [];
  for (const field of RECORD_FIELDS) {
    const before = text(line.before, field);
    const after = text(line.after, field);
    if (before === null && after === null) continue;
    if (partial && after === null) continue;
    rows.push({ field, before: line.before ? before : null, after });
  }
  return rows;
}

/** A mark shown on a History line when the record needs attention or differs from usual. */
export type LineBadge = 'flagged' | 'rate' | 'receipt' | 'foreign' | 'kitchen' | 'override';

/** What a line about an order says beyond its action. */
export interface OrderDetail {
  number: string | null;
  /** The item taken off the order. */
  item: { name: string; quantity: number | null } | null;
  /** The tables an order moved between, by the names they had then. */
  fromTable: string | null;
  toTable: string | null;
  /** Who takes a delivery to the customer, before and after the change. */
  fromDriver: string | null;
  toDriver: string | null;
  /** How many orders an order was split into. */
  splitInto: number | null;
  /** Items an order lost or gained when it was saved again. */
  removed: ItemCount[];
  added: ItemCount[];
}

export interface ItemCount {
  name: string;
  quantity: number;
}

function itemCounts(state: Record<string, unknown>, key: string): ItemCount[] {
  const raw = state[key];
  if (!Array.isArray(raw)) return [];
  const counts: ItemCount[] = [];
  for (const entry of raw) {
    if (!isRecord(entry)) continue;
    const name = word(entry, 'name');
    const quantity = numberIn(entry, 'quantity');
    if (name && quantity !== null) counts.push({ name, quantity });
  }
  return counts;
}

/** What a History line says in the list, read from its record. */
export interface LineSummary {
  /** The entry type code (drop, cash_in, cash_out) when the record has one. */
  type: string | null;
  description: string | null;
  /** The supplier a payment went to, by the name it had when the line was written. */
  supplierName: string | null;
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
  /** What an order line is about, or null for a line that is not about an order. */
  order: OrderDetail | null;
  /** Whom or what a people or device line is about, by name. */
  subject: string | null;
  /** The settings that changed. */
  settings: NamedSetting[];
  /** When the till says it was made, on a line that reached the server late. */
  madeAt: string | null;
  badges: LineBadge[];
}

const ORDER_PREFIX = 'order.';
const STOCK_PREFIX = 'stock.';
/** Written by the server when other lines go above the business's limits. */
const FLAGGED = 'history.flagged';
/** The safe is below zero after a rejection. Its amount is what the safe holds now. */
const SAFE_FLAGGED = 'register.entry.safe_flagged';

/** The item an item-voided line is about, kept under its own key beside the order. */
function voidedItem(state: Record<string, unknown>): Record<string, unknown> {
  return isRecord(state.item) ? state.item : {};
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** A number, or a string that is nothing but one. The server filters by the same rule. */
function numberIn(state: Record<string, unknown>, key: string): number | null {
  const raw = state[key];
  if (typeof raw === 'number') return Number.isFinite(raw) ? raw : null;
  return typeof raw === 'string' && /^[-+]?\d{1,20}(\.\d+)?$/.test(raw) ? Number(raw) : null;
}

/**
 * The money an order line is about, always money the business does not keep:
 * a refund, a voided order's total, the item taken off, or the new discount.
 */
function orderAmount(
  action: string,
  before: Record<string, unknown>,
  after: Record<string, unknown>
): number | null {
  switch (action) {
    case 'order.refunded':
      return numberIn(after, 'amount');
    case 'order.voided':
      return numberIn(before, 'total');
    case 'order.item_voided':
      return numberIn(voidedItem(before), 'total');
    case 'order.discounted': {
      const now = numberIn(after, 'discount_amount') ?? 0;
      const was = numberIn(before, 'discount_amount') ?? 0;
      return now > was ? now - was : null;
    }
    default:
      return null;
  }
}

function orderDetail(
  action: string,
  before: Record<string, unknown>,
  after: Record<string, unknown>
): OrderDetail {
  const into = after.into_order_ids;
  const item = action === 'order.item_voided' ? voidedItem(before) : {};
  const name = word(item, 'name');
  return {
    number: word(after, 'order_number') ?? word(before, 'order_number'),
    item: name ? { name, quantity: numberIn(item, 'quantity') } : null,
    fromTable: action === 'order.moved' ? word(before, 'table_name') : null,
    toTable: action === 'order.moved' ? word(after, 'table_name') : null,
    fromDriver: word(before, 'driver_name'),
    toDriver: word(after, 'driver_name'),
    splitInto: Array.isArray(into) ? into.length : null,
    removed: itemCounts(after, 'removed_items'),
    added: itemCounts(after, 'added_items'),
  };
}

function orderSummary(line: Pick<HistoryLine, 'action' | 'before' | 'after'>): LineSummary {
  const before = line.before ?? {};
  const after = line.after ?? {};
  const amount = orderAmount(line.action, before, after);
  const badges: LineBadge[] = [];
  if (voidedItem(before).after_kitchen === true) badges.push('kitchen');
  if (word(after, 'approval') === 'override') badges.push('override');
  return {
    type: null,
    description: null,
    supplierName: null,
    reason: null,
    receiptName: null,
    amount,
    currency: word(after, 'currency'),
    direction: amount === null ? null : 'out',
    swap: null,
    closeCount: null,
    order: orderDetail(line.action, before, after),
    subject: null,
    settings: [],
    madeAt: null,
    badges,
  };
}

const OUT_TYPES = new Set(['cash_out', 'expense', 'drop', 'swap_out']);
const IN_TYPES = new Set(['cash_in', 'swap_in', 'customer_payment', 'customer_deposit']);

function word(state: Record<string, unknown>, key: string): string | null {
  const value = state[key];
  return typeof value === 'string' && value.trim() !== '' ? value.trim() : null;
}

/** Summarise a line from its record as it became, or as it was when it was removed. */
export function lineSummary(line: Pick<HistoryLine, 'action' | 'before' | 'after'>): LineSummary {
  if (line.action.startsWith(ORDER_PREFIX)) return orderSummary(line);
  const state = line.after ?? line.before ?? {};
  const stockUsed = line.action.startsWith(STOCK_PREFIX)
    ? [word(state, 'quantity'), word(state, 'name')].filter(Boolean).join(' ')
    : '';
  const type = word(state, 'type');
  const closing = line.action === 'session.close.counted';
  const amount = numberIn(state, closing ? 'difference' : 'amount');
  const currency = word(state, 'currency');
  const baseCurrency = word(state, 'base_currency');
  const swapOut = swapLeg(state, 'out');
  const swapIn = swapLeg(state, 'in');
  const expected = word(state, 'expected');
  // An undone entry moved nothing in the end, whatever its type.
  const undone = line.action === 'register.entry.voided';
  // A close count's amount is how far the count is from what was expected.
  const direction = closing
    ? amount !== null && amount < 0
      ? 'out'
      : amount !== null && amount > 0
        ? 'in'
        : null
    : undone
      ? null
      : type && IN_TYPES.has(type)
        ? 'in'
        : type && OUT_TYPES.has(type)
          ? 'out'
          : null;

  const badges: LineBadge[] = [];
  if (line.action === FLAGGED || line.action === SAFE_FLAGGED) badges.push('flagged');
  if (word(state, 'rate_flag') !== null || word(state, 'flag') !== null) badges.push('rate');
  if (word(state, 'attachment_url') !== null || line.action === 'register.entry.receipt_attached')
    badges.push('receipt');
  if (currency !== null && baseCurrency !== null && currency !== baseCurrency)
    badges.push('foreign');

  return {
    type,
    description: stockUsed || word(state, 'description'),
    supplierName: word(state, 'supplier_name'),
    reason: word(state, 'reason'),
    receiptName: word(state, 'receipt_name'),
    amount,
    currency,
    direction,
    swap: swapOut !== null && swapIn !== null ? { out: swapOut, in: swapIn } : null,
    closeCount: closing && expected !== null ? { expected, counted: word(state, 'counted') } : null,
    order: null,
    subject: word(state, 'person') ?? word(state, 'register_name'),
    settings: changedSettings(state),
    madeAt: word(state, 'made_at'),
    badges,
  };
}

/** The words, under the app's History strings, for a review of each type of entry. */
export const REVIEWED_KEYS: Readonly<Record<string, string>> = {
  expense: 'reviewed.expense',
  cash_in: 'reviewed.cash_in',
  cash_out: 'reviewed.cash_out',
  drop: 'reviewed.drop',
  swap_out: 'reviewed.swap',
  swap_in: 'reviewed.swap',
  customer_payment: 'reviewed.customer_payment',
  customer_deposit: 'reviewed.customer_deposit',
  delivery_on_account: 'reviewed.delivery_on_account',
};

/** The key that names a review by the entry's type, or null when the type has no words. */
export function reviewedKey(summary: Pick<LineSummary, 'type' | 'swap'>): string | null {
  // A swap is reviewed as one entry, and its line stores the two legs without a type.
  const type = summary.swap ? 'swap_out' : summary.type;
  return (type && REVIEWED_KEYS[type]) || null;
}

/** Whether the line is under the till's account because its PIN sign-in could not be checked. */
export function isTillAccount(line: Pick<HistoryLine, 'after'>): boolean {
  return line.after?.actor_state === 'unproven';
}

const PIN_NOT_ACCEPTED = new Set(['people.pin_wrong', 'people.pin_locked']);

/** Whether the line's person was only chosen on screen: nobody proved it was them. */
export function namesChosenPerson(line: Pick<HistoryLine, 'action'>): boolean {
  return PIN_NOT_ACCEPTED.has(line.action);
}

/** The list each order change, cash entry or stock use picks its reason from. */
export type ReasonListName =
  | 'void'
  | 'refund'
  | 'discount'
  | 'cash'
  | 'waste'
  | 'staff_meal'
  | 'correction';
const REVIEWED = 'register.entry.reviewed';
const REASON_LISTS: Partial<Record<string, ReasonListName>> = {
  'order.voided': 'void',
  'order.refunded': 'refund',
  'order.discounted': 'discount',
  'register.entry.recorded': 'cash',
  'register.entry.receipt_attached': 'cash',
  // A confirmed entry keeps the cashier's reason. A rejection has one of its own.
  [REVIEWED]: 'cash',
  'stock.wasted': 'waste',
  'stock.staff_meal': 'staff_meal',
  'register.entry.voided': 'correction',
};

/** A stock entry the server refused, and somebody discarded at the till. Its reason is the entry's. */
const DISCARDED = 'stock.entry_discarded';
const USE_REASON_LISTS: Partial<Record<string, ReasonListName>> = {
  waste: 'waste',
  staff_meal: 'staff_meal',
};

/** Whether the line is a manager's rejection of an entry. */
export function isRejection(
  line: Pick<HistoryLine, 'action'> & Partial<Pick<HistoryLine, 'after'>>
): boolean {
  return line.action === REVIEWED && line.after?.review_status === 'rejected';
}

/**
 * A rejection's reason without its note. The server keeps both as one text: the
 * code of a listed reason, then the note. Any other text is whole, as written.
 */
export function splitRejection(text: string): { reason: string; note: string | null } {
  const [, reason, note] = /^([a-z]+(?:_[a-z]+)*): ([\s\S]+)$/.exec(text) ?? [];
  return reason && note ? { reason, note } : { reason: text, note: null };
}

/** The list a line's reason was picked from, or null when it was written or coded. */
export function reasonList(
  line: Pick<HistoryLine, 'action'> & Partial<Pick<HistoryLine, 'after'>>
): ReasonListName | null {
  if (line.action === DISCARDED) return USE_REASON_LISTS[String(line.after?.use_kind)] ?? null;
  if (isRejection(line)) return 'correction';
  return REASON_LISTS[line.action] ?? null;
}

/**
 * Who made the change. The server names the location's own people. A manager
 * who reviewed from Finance may not be one of them, so their line carries the
 * name. Null when neither knows it.
 */
export function personName(
  line: Pick<HistoryLine, 'employeeName'> & Partial<Pick<HistoryLine, 'after'>>
): string | null {
  return line.employeeName ?? word(line.after ?? {}, 'reviewed_by');
}

/** Why goods that came with a Register entry were flagged for a manager. */
const GOODS_FLAGS = [
  'purchase_order_closed',
  'purchase_order_supplier',
  'purchase_order_location',
  'purchase_order_exceeded',
  'product_missing',
  'stock_overflow',
  'unit_cost_zero',
  'unit_cost_out_of_range',
];

const GOODS_FLAGGED = 'register.entry.goods_flagged';
/** Why a manager should look at the bill an entry opened, or at the safe. */
const FLAG_KEYS: Partial<Record<string, Record<string, string>>> = {
  'register.entry.bill_flagged': { bill_without_supplier: 'billFlags.bill_without_supplier' },
  [SAFE_FLAGGED]: { safe_below_zero: 'safeFlags.safe_below_zero' },
};

const RATE_FLAGGED = new Set(['register.entry.rate_flagged', 'sale.cash.rate_flagged']);

/** The codes in a line's reason: flagged goods carry every flag, comma separated. */
export function reasonCodes(line: Pick<HistoryLine, 'action'>, reason: string): string[] {
  return line.action === GOODS_FLAGGED ? reason.split(',') : [reason];
}

/**
 * The key of a reason the server wrote as a code: a flagged rate's line gives
 * its flag, flagged goods one flag code each, a flagged bill or safe what is
 * wrong with it, and a flagged line the rule that raised it.
 */
export function codedReasonKey(line: Pick<HistoryLine, 'action'>, reason: string): string | null {
  if (RATE_FLAGGED.has(line.action)) return valueKey('rate_flag', reason);
  if (line.action === GOODS_FLAGGED)
    return GOODS_FLAGS.includes(reason) ? `goodsFlags.${reason}` : null;
  if (line.action === FLAGGED) return valueKey('rule', reason);
  return FLAG_KEYS[line.action]?.[reason] ?? null;
}

/**
 * Add the people named on History lines to those already known, so the person
 * filter still offers them when the staff list cannot be read.
 */
export function withPeopleFrom(
  known: StaffMember[],
  lines: (Pick<HistoryLine, 'employeeId' | 'employeeName'> & Partial<Pick<HistoryLine, 'after'>>)[]
): StaffMember[] {
  const ids = new Set(known.map((member) => member.userId));
  const added: StaffMember[] = [];
  for (const line of lines) {
    const name = personName(line);
    if (!name || ids.has(line.employeeId)) continue;
    ids.add(line.employeeId);
    added.push({ userId: line.employeeId, name });
  }
  return added.length === 0 ? known : [...known, ...added];
}
