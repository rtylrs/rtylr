import type { CheckoutPaymentMethod } from './checkoutWorkflow';
import type { Order, PaymentMethod, Receipt } from '../../shared/types/pos';
import { parseOrderNotes } from '../../shared/utils/orderNotes';

const RECEIPT_PAYMENT_METHOD: Record<CheckoutPaymentMethod, PaymentMethod> = {
  cash: 'cash',
  card: 'card',
  gift_card: 'gift_card',
  qr: 'other',
  on_account: 'on_account',
};

/**
 * The payment method as the receipt printer writes it. The printer prints the
 * text it is sent, in capitals, so the on account id is spelled as words.
 */
export function printedPaymentMethod(method: string): string {
  return method === 'on_account' ? 'on account' : method;
}

export function receiptAmountPaid(receipt: Receipt): number {
  return receipt.payments.reduce((sum, payment) => sum + payment.amount, 0);
}

export function receiptBalanceDue(receipt: Receipt): number {
  return Math.max(0, receipt.total - receiptAmountPaid(receipt));
}

interface BuildReceiptFromOrderParams {
  order: Order;
  method: CheckoutPaymentMethod;
  printedAt: string;
}

export function buildReceiptFromOrder({
  order,
  method,
  printedAt,
}: BuildReceiptFromOrderParams): Receipt {
  const { note, deliveryAddress } = parseOrderNotes(order.notes);
  return {
    id: `receipt-${order.id}`,
    orderId: order.id,
    orderNumber: order.number,
    total: order.total,
    printedAt,
    items: order.items.map((item) => ({
      name: item.name,
      qty: item.quantity,
      price: item.price,
      note: item.notes?.trim() || undefined,
    })),
    note: note || undefined,
    deliveryAddress: deliveryAddress || undefined,
    payments: [
      {
        id: `payment-${order.id}`,
        method: RECEIPT_PAYMENT_METHOD[method],
        amount: order.total,
        createdAt: printedAt,
      },
    ],
  };
}
