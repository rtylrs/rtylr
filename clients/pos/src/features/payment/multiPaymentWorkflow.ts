import type { PaymentEntry } from '../../shared/types/pos';
import type { ProcessPaymentRequest } from '@voxire/voxie/pos/orders/payments/v1/types';
import type { ChargeOrderRequest } from './checkoutWorkflow';

interface RedeemGiftCardTenderParams {
  code: string;
  orderId: string;
  amount: number;
}

interface FinalizeMultiPaymentParams {
  orderId: string | undefined;
  payments: PaymentEntry[];
  redeemGiftCard?: (params: RedeemGiftCardTenderParams) => Promise<void>;
  chargeOrder: (request: ChargeOrderRequest) => Promise<void>;
}

function parseOrderId(orderId: string | undefined): number {
  const numericOrderId = Number(orderId);
  if (!orderId || !Number.isInteger(numericOrderId) || numericOrderId <= 0) {
    throw new Error('Select a valid order before charging.');
  }
  return numericOrderId;
}

// The backend payment endpoint records one payment_method per order. A split
// tender is recorded as one payment for the combined amount under the method
// that covered the largest share, plus its cash part: the drawer counts only
// cashAmount, so $60 card and $40 cash puts $40 in the drawer, not $0 or $100.
// The tip is already collected as part of the tender amounts (the screen
// requires payments to cover the tip-inclusive total), so it must NOT be added
// again here.
export function collapsePayments(
  orderId: string,
  payments: PaymentEntry[]
): ProcessPaymentRequest {
  if (payments.length === 0) {
    throw new Error('Add at least one payment before charging.');
  }

  const byMethod = new Map<PaymentEntry['method'], number>();
  let amountPaid = 0;
  let cashAmount = 0;
  for (const entry of payments) {
    const amount = Number.isFinite(entry.amount) && entry.amount > 0 ? entry.amount : 0;
    amountPaid += amount;
    if (entry.method === 'cash') cashAmount += amount;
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
    amountPaid,
    cashAmount,
  };
}

export async function finalizeMultiPayment({
  orderId,
  payments,
  redeemGiftCard,
  chargeOrder,
}: FinalizeMultiPaymentParams): Promise<void> {
  const parsedOrderId = parseOrderId(orderId);
  const giftCardEntries = payments.filter((p) => p.method === 'gift_card');
  if (giftCardEntries.length > 0 && redeemGiftCard) {
    for (const entry of giftCardEntries) {
      const code = (entry.reference ?? '').trim();
      if (!code) {
        throw new Error('Enter and verify a gift card code for each gift card payment.');
      }
      await redeemGiftCard({
        code,
        orderId: String(parsedOrderId),
        amount: entry.amount,
      });
    }
  }
  // One key per Finalize press, carried by the request so a retry of the same
  // press is deduped while the next sale gets its own.
  await chargeOrder({
    ...collapsePayments(String(parsedOrderId), payments),
    idempotencyKey: crypto.randomUUID(),
  });
}
