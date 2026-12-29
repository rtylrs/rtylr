import type { ProcessRefundRequest } from '@voxire/voxie/pos/orders/refunds/v1/types';
import type { Receipt } from '../../shared/types/pos';
import { TranslatableError } from '../../shared/utils/translatableError';
import type { CashPart } from './refundCash';

interface BuildRefundRequestParams {
  orderId: string | undefined;
  fullRefund: boolean;
  amountInput: string;
  reason: string;
  /** What the cashier added to the reason; required by the server with Other. */
  note?: string;
  /** Order total from server order data; preferred over the local receipt. */
  orderTotal?: number;
  receipt?: Receipt;
  /** What the cashier confirmed goes back in cash: only that part moves the drawer. */
  cashPart: CashPart;
}

interface BuiltRefundRequest {
  payload: ProcessRefundRequest;
  cashRefundAmount: number;
}

interface ProcessRefundParams extends BuildRefundRequestParams {
  refundOrder: (payload: ProcessRefundRequest) => Promise<void>;
  recordCashRefund: (amount: number, orderId: string) => void;
}

function parseOrderId(orderId: string | undefined): number {
  const numericOrderId = Number(orderId);
  if (!orderId || !Number.isInteger(numericOrderId) || numericOrderId <= 0) {
    throw new TranslatableError('Select a valid order before refunding.', 'refund.errors.selectOrder');
  }
  return numericOrderId;
}

function parseRefundAmount(
  fullRefund: boolean,
  amountInput: string,
  orderTotal: number | undefined,
  receipt: Receipt | undefined,
): number {
  if (fullRefund) {
    // Server order total first; local receipts are keyed by local refs and
    // are usually absent for server orders.
    const total = orderTotal && orderTotal > 0 ? orderTotal : (receipt?.total ?? 0);
    if (total <= 0)
      throw new TranslatableError(
        'Cannot determine order total for full refund.',
        'refund.errors.totalUnknown'
      );
    return total;
  }
  const amount = Number(amountInput);
  if (!Number.isFinite(amount) || amount <= 0) {
    throw new TranslatableError('Enter a refund amount greater than zero.', 'refund.errors.amountRequired');
  }
  return amount;
}

// Cash handed back is recorded from what the cashier confirmed, not from
// receipt lookups: stored receipts are keyed by local refs and never match
// server order ids.
function confirmedCash(amount: number, cashPart: CashPart): number {
  if (cashPart === 'all') return amount;
  if (cashPart === 'none') return 0;
  if (!(cashPart >= 0 && cashPart <= amount)) {
    throw new TranslatableError('The cash part must be between zero and the refund.', 'refund.errors.cashPart');
  }
  return cashPart;
}

export function buildRefundRequest({
  orderId,
  fullRefund,
  amountInput,
  reason,
  note,
  orderTotal,
  receipt,
  cashPart,
}: BuildRefundRequestParams): BuiltRefundRequest {
  const numericOrderId = parseOrderId(orderId);
  const amount = parseRefundAmount(fullRefund, amountInput, orderTotal, receipt);
  const cashAmount = confirmedCash(amount, cashPart);

  return {
    payload: {
      orderId: String(numericOrderId),
      amount,
      cashAmount,
      reason,
      ...(note ? { note } : {}),
    },
    cashRefundAmount: cashAmount,
  };
}

export async function processRefund({
  refundOrder,
  recordCashRefund,
  ...params
}: ProcessRefundParams): Promise<void> {
  const refund = buildRefundRequest(params);
  await refundOrder(refund.payload);

  if (refund.cashRefundAmount > 0) {
    recordCashRefund(refund.cashRefundAmount, refund.payload.orderId ?? '');
  }
}
