import type { PaymentEntry } from '../../shared/types/pos';
import type { ProcessPaymentRequest } from '@voxire/voxie/pos/orders/payments/v1/types';
import type { ChargeOrderRequest } from './checkoutWorkflow';
import { roundCents } from '../../shared/utils/orderCalc';
import { chargeFailed } from './paymentFailure';

import { type GiftDrawer, type GiftScope, GiftOrderUnconfirmed, pendingGiftForMutation, settleGift } from './giftSettlement';

interface FinalizeMultiPaymentParams {
  orderId: string | undefined;
  payments: PaymentEntry[];
  gift?: { scope: GiftScope; drawer: GiftDrawer };
  chargeOrder: (request: ChargeOrderRequest) => Promise<void>;
  settle?: (post: () => Promise<void>) => Promise<void>;
}

function parseOrderId(orderId: string | undefined): number {
  const numericOrderId = Number(orderId);
  if (!orderId || !Number.isInteger(numericOrderId) || numericOrderId <= 0) {
    throw new Error('Select a valid order before charging.');
  }
  return numericOrderId;
}

/** What the customer paid in cash: entries never exceed what is owed, so change is already out. */
export function cashPart(payments: readonly PaymentEntry[]): number {
  return roundCents(payments.reduce(
    (sum, { method, amount }) => (method === 'cash' && Number.isFinite(amount) && amount > 0 ? sum + amount : sum),
    0,
  ));
}

// The backend payment endpoint records one payment_method per order. A split
// tender is recorded as one payment for the combined amount under the method
// that covered the largest share, plus its cash part: the drawer counts only
// cashAmount, so $60 card and $40 cash puts $40 in the drawer, not $0 or $100.
// Both sums are rounded to cents: $0.36 and $0.69 add up to 1.0499999999999998,
// which the server refuses as less than an order of $1.05.
export function collapsePayments(
  orderId: string,
  payments: PaymentEntry[]
): ProcessPaymentRequest {
  if (payments.length === 0) {
    throw new Error('Add at least one payment before charging.');
  }

  const byMethod = new Map<PaymentEntry['method'], number>();
  let amountPaid = 0;
  for (const entry of payments) {
    const amount = Number.isFinite(entry.amount) && entry.amount > 0 ? entry.amount : 0;
    amountPaid += amount;
    byMethod.set(entry.method, (byMethod.get(entry.method) ?? 0) + amount);
  }

  if (amountPaid <= 0) {
    throw new Error('Payment amounts must be greater than zero.');
  }

  let dominantMethod: PaymentEntry['method'] = payments[0].method;
  let dominantAmount = -1;
  for (const [method, amount] of byMethod) {
    if (amount > dominantAmount) {
      dominantMethod = method;
      dominantAmount = amount;
    }
  }

  return {
    orderId,
    paymentMethod: dominantMethod,
    amountPaid: roundCents(amountPaid),
    cashAmount: cashPart(payments),
  };
}

export async function finalizeMultiPayment({
  orderId,
  payments,
  gift,
  chargeOrder,
  settle = post => post(),
}: FinalizeMultiPaymentParams): Promise<void> {
  const parsedOrderId = parseOrderId(orderId);
  if (payments.some((p) => p.method === 'gift_card')) {
    if (!Number.isSafeInteger(parsedOrderId) || String(parsedOrderId) !== orderId) {
      throw new GiftOrderUnconfirmed();
    }
    return settleGift(orderId, payments, gift, settle).catch((error: unknown) => { throw chargeFailed(error); });
  }
  await settle(async () => {
    if (pendingGiftForMutation(parsedOrderId)) throw new GiftOrderUnconfirmed();
    // One key per Finalize press, carried by the request so a retry of the same
    // press is deduped while the next sale gets its own.
    await chargeOrder({
      ...collapsePayments(String(parsedOrderId), payments),
      idempotencyKey: crypto.randomUUID(),
    }).catch((error: unknown) => { throw chargeFailed(error); });
  });
}
