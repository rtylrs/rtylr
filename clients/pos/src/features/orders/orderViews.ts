import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { NAV_COUNTED_STATUSES } from '../../shared/utils/navOrderCounts';

export type OrderView = 'active' | 'past';

/** The statuses the sidebar counts as live, so the Active count matches its badge. */
export const ACTIVE_ORDER_STATUSES = NAV_COUNTED_STATUSES;

/**
 * Finished orders. held is in neither view: it is parked on the Held screen and
 * the sidebar does not count it either.
 */
export const PAST_ORDER_STATUSES = ['served', 'paid', 'cancelled', 'voided', 'refunded'] as const;

export type ActiveOrderStatus = (typeof ACTIVE_ORDER_STATUSES)[number];
export type PastOrderStatus = (typeof PAST_ORDER_STATUSES)[number];
export type OrderViewStatus = ActiveOrderStatus | PastOrderStatus;

export function orderViewStatuses(view: OrderView): readonly OrderViewStatus[] {
  return view === 'active' ? ACTIVE_ORDER_STATUSES : PAST_ORDER_STATUSES;
}

export function orderViewOf(status: string | undefined): OrderView | null {
  const normalized = String(status ?? '').toLowerCase();
  if ((ACTIVE_ORDER_STATUSES as readonly string[]).includes(normalized)) return 'active';
  if ((PAST_ORDER_STATUSES as readonly string[]).includes(normalized)) return 'past';
  return null;
}

/** The list's status query: one chip, or every status of the view (the server reads a comma list). */
export function orderViewStatusQuery(view: OrderView, filter: OrderViewStatus | 'all'): string {
  return filter === 'all' ? orderViewStatuses(view).join(',') : filter;
}

const isNone = (id: string | undefined): boolean => ['', '0'].includes(String(id ?? '').trim());

/**
 * An order a guest placed on the menu. No staff member made it, and it has no
 * register session until somebody takes its cash into their drawer.
 */
export function isOnlineMenuOrder(order: Order): boolean {
  return isNone(order.sessionId) || isNone(order.staffId);
}

function createdAtMs(order: Order): number {
  const ms = Date.parse(order.createdAt ?? '');
  return Number.isNaN(ms) ? 0 : ms;
}

/** Pending orders first (they need accepting), then everything oldest first. */
export function sortActiveOrders(orders: readonly Order[]): Order[] {
  return [...orders].sort((a, b) => {
    const aPending = a.status === 'pending' ? 0 : 1;
    const bPending = b.status === 'pending' ? 0 : 1;
    return aPending - bPending || createdAtMs(a) - createdAtMs(b);
  });
}
