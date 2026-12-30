import type { ProcessRefundRequest } from '@voxire/voxie/pos/orders/refunds/v1/types';
import { TranslatableError } from '../../shared/utils/translatableError';
import type { CashPart } from './refundCash';

interface BuildRefundRequestParams {
  orderId: string | undefined;
  /** The whole refund, as the cashier confirmed it. */
  amount: number;
  reason: string;
  /** What the cashier added to the reason; required by the server with Other. */
  note?: string;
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
  amount,
  reason,
  note,
  cashPart,
}: BuildRefundRequestParams): BuiltRefundRequest {
  const numericOrderId = parseOrderId(orderId);
  if (!Number.isFinite(amount) || amount <= 0) {
    throw new TranslatableError('Enter a refund amount greater than zero.', 'refund.errors.amountRequired');
  }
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
