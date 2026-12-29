import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { useCartStore, type CartItem } from '../../shared/stores/cartStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { buildReceiptFromOrder } from '../receipts/orderReceipt';

/** Every way of paying, a customer's account too, leaves the order marked as paid. */
export function isPaidOrder(order: Order): boolean {
  return order.paymentStatus === 'paid' || order.status === 'paid';
}

/** The server keeps its own name for a product, and tells no id for a combo. */
function lineKey(productId: number, name: string | undefined): string {
  return productId > 0 ? `product:${productId}` : `combo:${(name ?? '').trim().toLowerCase()}`;
}

function quantities(lines: Array<[key: string, quantity: number]>): string {
  const sums = new Map<string, number>();
  for (const [key, quantity] of lines) sums.set(key, (sums.get(key) ?? 0) + quantity);
  return JSON.stringify([...sums].sort(([a], [b]) => (a < b ? -1 : 1)));
}

/** Whether the cart still is what was paid: the same lines for the same money. */
export function isCartOfOrder(order: Order, items: readonly CartItem[], total: number): boolean {
  // The server rounds each amount to a cent, the cart does not round at all.
  const rounding = 0.005 * (items.length + 1);
  return (
    quantities(
      items.map((item) => [lineKey(item.comboId ? 0 : item.productId, item.name), item.quantity])
    ) ===
      quantities(
        (order.items ?? []).map((item) => [
          lineKey(Number(item.menuItemId ?? 0), item.name),
          item.quantity ?? 1,
        ])
      ) && Math.abs((order.total ?? 0) - total) <= rounding
  );
}

/** What became of a cart whose order the server already has as paid. */
export interface PaidCart {
  orderId: number;
  number: string;
  /** False when the cart was changed after it was paid, so it was left as it is. */
  closed: boolean;
}

/**
 * The cart's order is already paid, so nothing may be saved or charged again.
 * An unchanged cart is finished here: its receipt is stored and a new order
 * starts. A changed one is for the cashier to decide.
 */
export function closePaidCart(order: Order, check: () => void): PaidCart {
  check();
  const { items, total, tipAmount, newOrder } = useCartStore.getState();
  const paid = { orderId: Number(order.id), number: order.orderNumber || String(order.id) };
  if (!isCartOfOrder(order, items, Math.max(0, total() - tipAmount))) {
    return { ...paid, closed: false };
  }
  const { receipts, add } = useReceiptsStore.getState();
  if (!receipts.some((receipt) => receipt.id === String(order.id))) {
    add(buildReceiptFromOrder(order));
  }
  newOrder();
  return { ...paid, closed: true };
}
