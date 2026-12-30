import type { CheckoutPaymentMethod } from './checkoutWorkflow';
import type { Order, PaymentMethod, Receipt } from '../../shared/types/pos';
import { roundCents, roundTotal } from '../../shared/utils/orderCalc';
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

/** How the total of a sale came about. */
export interface ReceiptAmounts {
  subtotal: number;
  discount: number;
  tax: number;
  tip: number;
  total: number;
}

/**
 * The money lines as the printer takes them. It refuses a receipt whose lines
 * miss the total, which happens to lines rounded one by one. A cent too much or
 * too little goes into the discount, or off the subtotal when there is none, and
 * never into the tax. Lines that miss by more are left out: the total is right.
 */
export function printedAmounts(sale: ReceiptAmounts): ReceiptAmounts {
  const total = roundTotal(sale.total);
  let subtotal = roundTotal(sale.subtotal);
  let discount = roundTotal(sale.discount);
  const tax = roundTotal(sale.tax);
  const tip = roundTotal(sale.tip);

  const off = roundCents(subtotal - discount + tax + tip - total);
  if (discount > 0) discount = roundCents(discount + off);
  else subtotal = roundCents(subtotal - off);

  const alone = !(Math.abs(off) <= 0.01) || subtotal < 0 || discount > subtotal;
  return alone
    ? { subtotal: total, discount: 0, tax: 0, tip: 0, total }
    : { subtotal, discount, tax, tip, total };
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
