/**
 * The order statuses the sidebar counts. pending is an order waiting to be
 * accepted (online menu orders arrive this way); confirmed, preparing and
 * ready are exactly the orders the KDS lists (onion ListActiveKDSOrders).
 * held, served, paid, voided, refunded and cancelled are finished or parked.
 */
export const NAV_COUNTED_STATUSES = ['pending', 'confirmed', 'preparing', 'ready'] as const;

export type NavCountedStatus = (typeof NAV_COUNTED_STATUSES)[number];
export type OrderStatusTotals = Record<NavCountedStatus, number>;

export interface NavCount {
  newCount: number;
  liveCount: number;
}

export interface NavOrderCounts {
  orders: NavCount;
  kds: NavCount;
}

const BADGE_CAP = 99;

function safeTotal(value: number): number {
  return Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;
}

/**
 * Orders: new = still pending, live = pending through ready.
 * KDS: new = confirmed tickets nobody has started (useKDSOrders maps them to
 * 'new'), live = every ticket still on the line (new, cooking, ready).
 */
export function computeNavOrderCounts(totals: OrderStatusTotals): NavOrderCounts {
  const pending = safeTotal(totals.pending);
  const confirmed = safeTotal(totals.confirmed);
  const onKitchenLine = confirmed + safeTotal(totals.preparing) + safeTotal(totals.ready);
  return {
    orders: { newCount: pending, liveCount: pending + onKitchenLine },
    kds: { newCount: confirmed, liveCount: onKitchenLine },
  };
}

export function formatNavCount(value: number): string {
  return value > BADGE_CAP ? `${BADGE_CAP}+` : String(value);
}

export function hasNavCount(count: NavCount | undefined): count is NavCount {
  return !!count && (count.newCount > 0 || count.liveCount > 0);
}

/** "Orders, 2 new, 5 live": the link's accessible name when it has counts. */
export function describeNavCount(label: string, count: NavCount): string {
  return `${label}, ${formatNavCount(count.newCount)} new, ${formatNavCount(count.liveCount)} live`;
}
