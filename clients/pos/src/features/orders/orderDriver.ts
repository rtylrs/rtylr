import type { Order } from '@voxire/voxie/pos/orders/v1/types';

const CLOSED = ['paid', 'completed', 'cancelled', 'voided', 'refunded'];

/** The server takes a driver only on a delivery order that nobody has paid yet. */
export function takesDriver(order: Order): boolean {
  return (
    order.type === 'delivery' &&
    (order.paymentStatus || 'unpaid') === 'unpaid' &&
    !CLOSED.includes(String(order.status ?? ''))
  );
}

/** The location whose staff can take the order, or null when the order has none. */
export function driverLocation(order: Order): number | null {
  const id = Number(order.locationId ?? 0);
  return id > 0 ? id : null;
}

export function driverId(order: Order): string {
  return order.driverUserId && order.driverUserId !== '0' ? order.driverUserId : '';
}
