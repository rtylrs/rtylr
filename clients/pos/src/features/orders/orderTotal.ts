import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { useCartStore } from '../../shared/stores/cartStore';
import { roundTotal } from '../../shared/utils/orderCalc';
import { TranslatableError } from '../../shared/utils/translatableError';

/** The order comes to another total than the one the cashier confirmed. */
export class OrderTotalChangedError extends TranslatableError {
  constructor() {
    super('The total of this order has changed.', 'payment.totalChanged');
  }
}

export function sameTotal(a: number, b: number): boolean {
  return roundTotal(a) === roundTotal(b);
}

/**
 * The total to charge for the cart's own order, just saved and read back. When
 * the server comes to another total than the cart, a discount or a price
 * changed without this cart: it takes the server's totals, and the cashier has
 * to see and confirm them first.
 */
export function confirmOrderTotal(order: Order): number {
  const { total, tipAmount, takeServerTotals } = useCartStore.getState();
  // The server leaves out an amount of zero.
  const saved = order.total ?? 0;
  if (sameTotal(saved, total() - tipAmount)) return saved;
  takeServerTotals(order);
  throw new OrderTotalChangedError();
}
