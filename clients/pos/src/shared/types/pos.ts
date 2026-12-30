// Shared POS types used across the new screens, components, hooks and stores.

export interface MenuItem {
  id: string;
  name: string;
  price: number;
  category: string;
  image?: string;
  available?: boolean;
  sku?: string;
  stock?: number;
  description?: string;
  taxRate?: number;
  barcode?: string;
}

export interface Modifier {
  id: string;
  name: string;
  priceDelta: number;
  group?: string;
  required?: boolean;
  defaultSelected?: boolean;
}

export interface ModifierGroup {
  id: string;
  name: string;
  min: number;
  max: number;
  modifiers: Modifier[];
}

export interface Combo {
  id: string;
  name: string;
  price: number;
  items: { itemId: string; qty: number; name?: string }[];
  description?: string;
}

export interface GiftCard {
  id: string;
  code: string;
  balance: number;
  issuedAt: string;
  active: boolean;
  customerName?: string;
}

export interface Customer {
  id: string;
  name: string;
  phone?: string;
  email?: string;
  loyaltyPoints?: number;
  lastVisit?: string;
}

export type OrderStatus =
  | 'pending'
  | 'confirmed'
  | 'preparing'
  | 'ready'
  | 'served'
  | 'paid'
  | 'cancelled'
  | 'voided'
  | 'refunded'
  | 'held'
  | 'open'
  | 'sent';

export interface OrderLineItem {
  id: string;
  name: string;
  price: number;
  quantity: number;
  sku?: string;
  total?: number;
  status?: string;
  modifiers?: Modifier[];
  notes?: string;
  course?: 'appetizer' | 'main' | 'dessert' | 'drink' | 'other';
  seat?: number;
}

export interface Order {
  id: string;
  number?: string;
  tableNumber?: string | null;
  customerId?: string;
  status: OrderStatus;
  items: OrderLineItem[];
  subtotal: number;
  tax: number;
  tip: number;
  discount: number;
  total: number;
  createdAt: string;
  updatedAt?: string;
  paidAt?: string;
  notes?: string;
}

export type PaymentMethod = 'cash' | 'card' | 'gift_card' | 'other' | 'on_account';

export interface PaymentEntry {
  id: string;
  method: PaymentMethod;
  amount: number;
  reference?: string;
  tipAmount?: number;
  /** The part of an order split by amount that this pays, from 1. Stays on the till. */
  part?: number;
  createdAt: string;
}

export type ReceiptPaymentStatus = 'unpaid' | 'partial' | 'paid' | 'refunded';

export interface Receipt {
  id: string;
  orderId: string;
  /** The POS order number ("ORD-20261201-0042"); absent while an offline sale has none. */
  orderNumber?: string;
  /** Server order id of a counter order that offers the Rennili QR; absent otherwise. */
  counterTicketOrderId?: string;
  total: number;
  customerName?: string;
  emailed?: boolean;
  printedAt: string;
  items: { name: string; qty: number; price: number; note?: string }[];
  note?: string;
  deliveryAddress?: string;
  /** Money really taken: empty while nobody has paid. */
  payments: PaymentEntry[];
  /** Absent on a receipt made at checkout, which is paid. */
  paymentStatus?: ReceiptPaymentStatus;
}

export interface MovementTotal {
  currency: string;
  kind: string;
  paymentMethod: string;
  amount: string;
}

export interface DaySummary {
  movementTotals?: MovementTotal[];
  date: string;
  /**
   * The drawer's own currency, every amount here is in it: the open
   * session's, as the server counts it. Absent offline before it was read.
   */
  currency?: string;
  grossSales: number;
  netSales: number;
  taxCollected: number;
  tips: number;
  refunds: number;
  voids: number;
  orderCount: number;
  averageTicket: number;
  cashDrops: number;
  openingFloat: number;
  /** Cash this register's drawer should hold. */
  closingCash: number;
  /**
   * 'server' when closingCash is the open session's own figure, the same one
   * Close Session shows; 'device' when the server could not be reached and it
   * was worked out from this device's own drawer movements.
   */
  expectedCashSource: 'server' | 'device';
  /** Cash sales across every register for the day: business-wide, not this drawer. */
  cashSalesAllRegisters: number;
}

/**
 * The money a queued offline sale already took from the customer.
 *
 * CreateOrderRequest carries no amount, so the tender is captured at checkout -
 * while the cash is still in the drawer - and stored with the queue entry. It
 * has to live on the entry itself: a separate store left a window in which the
 * entry existed with no tender, which is what the old payload-fingerprint
 * matching heuristic existed to paper over.
 */
/** One currency of a sale's cash, at the rate the till had when it was taken. */
export interface OfflineCashLine {
  currency: string;
  amount: number;
  exchangeRate?: string;
}

export interface OfflineTender {
  paymentMethod: string;
  amountPaid: number;
  /** Local order id the tender was taken against; shown on the queue screen. */
  localOrderId: string;
  /**
   * A sale taken in more than one currency keeps its cash lines and the
   * till's rate for the drawer's currency, so the replay is valued at the
   * rates of the moment it was taken, not at today's.
   */
  cashTendered?: OfflineCashLine[];
  changeGiven?: OfflineCashLine[];
  orderExchangeRate?: string;
}

/** The failed sends of a queued entry that count towards giving up. */
export interface FailedTries {
  failedAttempts: number;
  /** When the first of them was. */
  failingSince?: string;
}

export interface OfflineQueuedOrder {
  id: string;
  /** Business id captured when the sale was queued so replay announces its origin. */
  businessId?: string | null;
  /** Location id captured when the sale was queued. */
  locationId?: number | null;
  /** Register session id captured when the sale was queued. */
  sessionId?: number | null;
  /** Operator/user id captured when the sale was queued. */
  userId?: string | null;
  /** Generated Voxie CreateOrderRequest, replayed verbatim on reconnect. */
  order: import('@voxire/voxie/pos/orders/v1/types').CreateOrderRequest;
  queuedAt: string;
  retries: number;
  lastError?: string;
  /** Failed sends counted towards giving up; absent on an entry from an older build. */
  failedAttempts?: number;
  failingSince?: string;
  /** The last send got no answer, so the server may have the sale; absent on an entry from an older build. */
  unanswered?: boolean;
  /** When that send failed. */
  failedAt?: string;
  status: 'pending' | 'syncing' | 'failed';
  /**
   * Optional only because an entry persisted by an older build has none: this
   * is a persisted shape read back across versions, not a value `enqueue` is
   * allowed to omit. The drain backfills both fields below before its first
   * send, so an entry read here is never replayed without them.
   */
  tender?: OfflineTender;
  /**
   * Idempotency-Key minted once for the user action that queued this sale, and
   * replayed verbatim by every drain and every manual Retry. The server answers
   * 428 without it and dedups on it, so a crash between sending the charge and
   * reading the response re-issues the same key instead of minting a second one
   * for what is the same sale.
   */
  idempotencyKey?: string;
  /**
   * Order id returned by createOrder, written here BEFORE the charge. A crash
   * from then on replays this charge - which the server makes a no-op on an
   * already-paid order - instead of creating a second sale.
   */
  serverOrderId?: string;
}
