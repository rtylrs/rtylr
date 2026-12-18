export const LEGACY_QUARANTINE_KEY = 'pos-legacy-quarantine-v1';

export const LEGACY_UNKEYED_POS_KEYS = [
  'pos-active-cart',
  'pos-held-orders',
  'pos-offline-queue',
  'pos-cash-movement-queue',
  'pos-session-close-queue',
  'pos-cash-drawer',
  'pos-receipts',
  'pos-gift-cards',
  'pos-settings',
  'pos-terminal-context',
  'pos-user-store',
  'employee-session',
] as const;

export interface LegacyQuarantineSummary {
  ordersCount: number;
  ordersTotal: number;
  cashMovementsCount: number;
  cashMovementsTotal: number;
  sessionClosesCount: number;
  sessionClosesTotal: number;
  heldOrdersCount: number;
  heldOrdersTotal: number;
  cartItemsCount: number;
  cartTotal: number;
  totalItems: number;
  totalAmount: number;
}

export interface LegacyQuarantineRecord {
  version: 1;
  quarantinedAt: string;
  summary: LegacyQuarantineSummary;
  entries: {
    orders: unknown[];
    cashMovements: unknown[];
    sessionCloses: unknown[];
    heldOrders: unknown[];
    cartItems: unknown[];
  };
}

type QuarantineListener = (record: LegacyQuarantineRecord | null) => void;
const listeners = new Set<QuarantineListener>();

function notifyListeners(record: LegacyQuarantineRecord | null): void {
  for (const listener of listeners) {
    try {
      listener(record);
    } catch {
      // Ignore subscriber errors.
    }
  }
}

export function onLegacyQuarantineChange(listener: QuarantineListener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function resolveStorage(
  override?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
): Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null {
  if (override) return override;
  if (typeof window === 'undefined') return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function safeParseEnvelopeState(raw: string | null): Record<string, unknown> | null {
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return null;
    const obj = parsed as Record<string, unknown>;
    if (obj.state && typeof obj.state === 'object') {
      return obj.state as Record<string, unknown>;
    }
    return obj;
  } catch {
    return null;
  }
}

function asNonNegativeNumber(value: unknown): number {
  const num = Number(value);
  return Number.isFinite(num) && num > 0 ? num : 0;
}

function roundMoney(value: number): number {
  return Number(value.toFixed(2));
}

function sumQueuedOrderTotal(entry: unknown): number {
  if (!entry || typeof entry !== 'object') return 0;
  const record = entry as Record<string, unknown>;
  const tender = record.tender as Record<string, unknown> | undefined;
  const amountPaid = asNonNegativeNumber(tender?.amountPaid);
  if (amountPaid > 0) return amountPaid;
  const order = record.order as Record<string, unknown> | undefined;
  const items = Array.isArray(order?.items) ? order.items : [];
  return items.reduce((sum, item) => {
    if (!item || typeof item !== 'object') return sum;
    const line = item as Record<string, unknown>;
    return sum + asNonNegativeNumber(line.unitPrice ?? line.price) * asNonNegativeNumber(line.quantity ?? 1);
  }, 0);
}

function sumCashMovementAmount(entry: unknown): number {
  if (!entry || typeof entry !== 'object') return 0;
  const payload = (entry as Record<string, unknown>).payload as Record<string, unknown> | undefined;
  return asNonNegativeNumber(payload?.amount);
}

function sumSessionCloseAmount(entry: unknown): number {
  if (!entry || typeof entry !== 'object') return 0;
  const payload = (entry as Record<string, unknown>).payload as Record<string, unknown> | undefined;
  return asNonNegativeNumber(payload?.closingFloat);
}

function sumHeldOrderTotal(order: unknown): number {
  if (!order || typeof order !== 'object') return 0;
  const items = Array.isArray((order as Record<string, unknown>).items)
    ? ((order as Record<string, unknown>).items as unknown[])
    : [];
  return items.reduce<number>((sum, item) => {
    if (!item || typeof item !== 'object') return sum;
    const line = item as Record<string, unknown>;
    return sum + asNonNegativeNumber(line.price) * asNonNegativeNumber(line.quantity ?? 1);
  }, 0);
}

function sumCartItemTotal(item: unknown): number {
  if (!item || typeof item !== 'object') return 0;
  const line = item as Record<string, unknown>;
  return asNonNegativeNumber(line.unitPrice ?? line.price) * asNonNegativeNumber(line.quantity ?? 1);
}

function buildSummary(entries: LegacyQuarantineRecord['entries']): LegacyQuarantineSummary {
  const ordersTotal = roundMoney(
    entries.orders.reduce<number>((s, e) => s + sumQueuedOrderTotal(e), 0)
  );
  const cashMovementsTotal = roundMoney(
    entries.cashMovements.reduce<number>((s, e) => s + sumCashMovementAmount(e), 0)
  );
  const sessionClosesTotal = roundMoney(
    entries.sessionCloses.reduce<number>((s, e) => s + sumSessionCloseAmount(e), 0)
  );
  const heldOrdersTotal = roundMoney(
    entries.heldOrders.reduce<number>((s, e) => s + sumHeldOrderTotal(e), 0)
  );
  const cartTotal = roundMoney(
    entries.cartItems.reduce<number>((s, e) => s + sumCartItemTotal(e), 0)
  );

  const ordersCount = entries.orders.length;
  const cashMovementsCount = entries.cashMovements.length;
  const sessionClosesCount = entries.sessionCloses.length;
  const heldOrdersCount = entries.heldOrders.length;
  const cartItemsCount = entries.cartItems.length;

  return {
    ordersCount,
    ordersTotal,
    cashMovementsCount,
    cashMovementsTotal,
    sessionClosesCount,
    sessionClosesTotal,
    heldOrdersCount,
    heldOrdersTotal,
    cartItemsCount,
    cartTotal,
    totalItems:
      ordersCount + cashMovementsCount + sessionClosesCount + heldOrdersCount + cartItemsCount,
    totalAmount: roundMoney(ordersTotal + cashMovementsTotal + heldOrdersTotal + cartTotal),
  };
}

export function readLegacyQuarantine(
  storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
): LegacyQuarantineRecord | null {
  const store = resolveStorage(storage);
  if (!store) return null;
  try {
    const raw = store.getItem(LEGACY_QUARANTINE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<LegacyQuarantineRecord> | null;
    if (!parsed || parsed.version !== 1 || !parsed.entries) return null;
    const entries: LegacyQuarantineRecord['entries'] = {
      orders: Array.isArray(parsed.entries.orders) ? parsed.entries.orders : [],
      cashMovements: Array.isArray(parsed.entries.cashMovements) ? parsed.entries.cashMovements : [],
      sessionCloses: Array.isArray(parsed.entries.sessionCloses) ? parsed.entries.sessionCloses : [],
      heldOrders: Array.isArray(parsed.entries.heldOrders) ? parsed.entries.heldOrders : [],
      cartItems: Array.isArray(parsed.entries.cartItems) ? parsed.entries.cartItems : [],
    };
    const summary = buildSummary(entries);
    if (summary.totalItems === 0) return null;
    return {
      version: 1,
      quarantinedAt:
        typeof parsed.quarantinedAt === 'string'
          ? parsed.quarantinedAt
          : new Date().toISOString(),
      summary,
      entries,
    };
  } catch {
    return null;
  }
}

/**
 * Moves any pre-update unkeyed POS localStorage records out of live keys into
 * a quarantine key without sending them. Removes all legacy unkeyed keys so
 * unattributed data cannot hydrate into any business session.
 */
export function quarantineLegacyUnkeyedStorage(
  storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
): LegacyQuarantineRecord | null {
  const store = resolveStorage(storage);
  if (!store) return null;

  const existing = readLegacyQuarantine(store);

  const ordersState = safeParseEnvelopeState(store.getItem('pos-offline-queue'));
  const cashState = safeParseEnvelopeState(store.getItem('pos-cash-movement-queue'));
  const closeState = safeParseEnvelopeState(store.getItem('pos-session-close-queue'));
  const heldState = safeParseEnvelopeState(store.getItem('pos-held-orders'));
  const cartState = safeParseEnvelopeState(store.getItem('pos-active-cart'));

  const newOrders = Array.isArray(ordersState?.queue) ? ordersState.queue : [];
  const newCashMovements = Array.isArray(cashState?.queue) ? cashState.queue : [];
  const newSessionCloses = Array.isArray(closeState?.queue) ? closeState.queue : [];
  const newHeldOrders = Array.isArray(heldState?.orders) ? heldState.orders : [];
  const newCartItems = Array.isArray(cartState?.items) ? cartState.items : [];

  const mergedEntries: LegacyQuarantineRecord['entries'] = {
    orders: [...(existing?.entries.orders ?? []), ...newOrders],
    cashMovements: [...(existing?.entries.cashMovements ?? []), ...newCashMovements],
    sessionCloses: [...(existing?.entries.sessionCloses ?? []), ...newSessionCloses],
    heldOrders: [...(existing?.entries.heldOrders ?? []), ...newHeldOrders],
    cartItems: [...(existing?.entries.cartItems ?? []), ...newCartItems],
  };

  const summary = buildSummary(mergedEntries);
  let record: LegacyQuarantineRecord | null = null;

  if (summary.totalItems > 0) {
    record = {
      version: 1,
      quarantinedAt: existing?.quarantinedAt ?? new Date().toISOString(),
      summary,
      entries: mergedEntries,
    };
    try {
      store.setItem(LEGACY_QUARANTINE_KEY, JSON.stringify(record));
    } catch {
      // Do not remove legacy keys if quarantine write failed.
      return existing;
    }
  }

  for (const legacyKey of LEGACY_UNKEYED_POS_KEYS) {
    try {
      store.removeItem(legacyKey);
    } catch {
      // Ignore storage removal errors.
    }
  }

  notifyListeners(record);
  return record;
}

export function discardLegacyQuarantine(
  storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
): void {
  const store = resolveStorage(storage);
  if (!store) return;
  try {
    store.removeItem(LEGACY_QUARANTINE_KEY);
  } catch {
    // Ignore storage removal errors.
  }
  notifyListeners(null);
}

export function buildLegacyQuarantineExportJson(record: LegacyQuarantineRecord): string {
  return JSON.stringify(record, null, 2);
}
