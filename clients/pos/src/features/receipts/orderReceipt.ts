import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import type { PaymentMethod, Receipt, ReceiptPaymentStatus } from '../../shared/types/pos';
import { parseOrderNotes } from '../../shared/utils/orderNotes';

function normalizePaymentMethod(method: string | undefined): PaymentMethod {
  switch (method) {
    case 'cash':
    case 'card':
    case 'gift_card':
    case 'on_account':
      return method;
    default:
      return 'other';
  }
}

function paymentStatusOf(order: Order): ReceiptPaymentStatus {
  switch (order.paymentStatus) {
    case 'paid':
    case 'refunded':
    case 'unpaid':
      return order.paymentStatus;
    case 'partial':
      return (order.amountPaid ?? 0) > 0 ? 'partial' : 'unpaid';
    default:
      return order.paidAt ? 'paid' : 'unpaid';
  }
}

/** What the order left in the till. Cash is recorded with the change still in it. */
function amountTaken(order: Order): number {
  const taken = (order.amountPaid ?? 0) - (order.changeDue ?? 0);
  if (taken > 0) return taken;
  // Orders paid online or put on account are settled with no amount recorded.
  return order.total ?? 0;
}

export function buildReceiptFromOrder(order: Order): Receipt {
  const id = String(order.id ?? '');
  const timestamp = order.paidAt || order.createdAt || new Date().toISOString();
  const total = order.total ?? 0;
  const items = (order.items ?? []).map((item) => {
    const qty = item.quantity ?? 1;
    const unitPrice =
      item.unitPrice != null && item.unitPrice > 0
        ? item.unitPrice
        : qty > 0 && item.total != null
          ? item.total / qty
          : 0;
    return {
      name: item.name || 'Item',
      qty,
      price: unitPrice,
      note: item.notes?.trim() || undefined,
    };
  });

  const { note, deliveryAddress } = parseOrderNotes(order.notes);
  const paymentStatus = paymentStatusOf(order);

  return {
    id,
    orderId: order.orderNumber || id,
    orderNumber: order.orderNumber || undefined,
    total,
    customerName: order.customerName || undefined,
    note: note || undefined,
    deliveryAddress: deliveryAddress || undefined,
    printedAt: timestamp,
    items,
    payments:
      paymentStatus === 'unpaid'
        ? []
        : [
            {
              id: `payment-${id}`,
              method: normalizePaymentMethod(order.paymentMethod),
              amount: amountTaken(order),
              createdAt: timestamp,
            },
          ],
    paymentStatus,
  };
}
