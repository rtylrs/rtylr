// Pure helpers for working with order status values.

import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import type { OrderStatus } from '../types/pos';

const ORDER_STATUS_LABEL_KEYS: Record<OrderStatus, string> = {
  pending: 'orderStatus.pending',
  confirmed: 'orderStatus.confirmed',
  preparing: 'orderStatus.preparing',
  open: 'orderStatus.open',
  sent: 'orderStatus.sent',
  ready: 'orderStatus.ready',
  served: 'orderStatus.served',
  paid: 'orderStatus.paid',
  cancelled: 'orderStatus.cancelled',
  voided: 'orderStatus.voided',
  refunded: 'orderStatus.refunded',
  held: 'orderStatus.held',
};

/**
 * Return the label for an order status in the cashier's language. A status
 * the server adds before this app knows it is shown as sent.
 */
export function orderStatusLabel(status: OrderStatus, t: (key: string) => string): string {
  const key = ORDER_STATUS_LABEL_KEYS[status];
  return key ? t(key) : status;
}

/** Return true if the order can still be modified (not yet finalized). */
export function isOrderEditable(status: OrderStatus): boolean {
  return ['pending', 'confirmed', 'preparing', 'ready', 'served', 'held', 'open', 'sent'].includes(status);
}

/** Return true if the order has been fully settled (no further action needed). */
export function isOrderFinalized(status: OrderStatus): boolean {
  return status === 'paid' || status === 'voided' || status === 'refunded' || status === 'cancelled';
}

type RefundFacts = Pick<Order, 'status' | 'paymentStatus' | 'paymentMethod'>;

/**
 * Why the server refuses every refund of an order, or null when it takes one.
 * An order that was refunded in full is not refused here: nothing is left on it.
 */
export function refundRefusal(order: RefundFacts): 'onAccount' | 'reversed' | 'notPaid' | null {
  if (order.paymentMethod === 'on_account') return 'onAccount';
  if (order.status === 'voided' || order.status === 'cancelled') return 'reversed';
  return order.paymentStatus === 'paid' || order.paymentStatus === 'refunded' ? null : 'notPaid';
}

/** Return true if the order can be refunded and was not refunded in full. */
export function isRefundable(order: RefundFacts): boolean {
  return refundRefusal(order) === null && order.paymentStatus !== 'refunded' && order.status !== 'refunded';
}

/** Return true if the order is eligible for a void. */
export function isVoidable(status: OrderStatus): boolean {
  return isOrderEditable(status);
}

/** Return the CSS class suffix representing the order status colour. */
export function orderStatusColor(
  status: OrderStatus,
): 'green' | 'yellow' | 'blue' | 'red' | 'gray' {
  switch (status) {
    case 'paid':
      return 'green';
    case 'open':
    case 'pending':
    case 'confirmed':
      return 'blue';
    case 'sent':
    case 'preparing':
    case 'ready':
    case 'served':
    case 'held':
      return 'yellow';
    case 'voided':
    case 'refunded':
    case 'cancelled':
      return 'red';
    default:
      return 'gray';
  }
}
