import type { DiscountOrderRequest } from '@voxire/voxie/pos/orders/discounts/v1/types';
import { TranslatableError } from '../../shared/utils/translatableError';

export type DiscountMode = 'percent' | 'flat';

interface BuildDiscountRequestParams {
  orderId: string | undefined;
  mode: DiscountMode;
  valueInput: string;
  reason?: string;
  /** What the cashier added to the reason; required by the server with Other. */
  note?: string;
}

interface DiscountRequest {
  payload: DiscountOrderRequest;
}

function positiveInteger(value: unknown): number | null {
  const numeric = Number(value);
  if (!Number.isFinite(numeric) || numeric <= 0) return null;
  return Math.floor(numeric);
}

function discountValue(mode: DiscountMode, valueInput: string): number {
  const value = Number(valueInput);
  if (!Number.isFinite(value) || value <= 0) {
    throw new TranslatableError('Enter a discount greater than zero.', 'discount.errors.amountRequired');
  }
  // A typo like "150" must be rejected outright, never silently turned into
  // a free order.
  if (mode === 'percent' && value > 100) {
    throw new TranslatableError('Percent discounts cannot exceed 100%.', 'discount.errors.percentTooHigh');
  }
  return value;
}

export function buildDiscountRequest({
  orderId,
  mode,
  valueInput,
  reason = '',
  note = '',
}: BuildDiscountRequestParams): DiscountRequest {
  const normalizedOrderId = positiveInteger(orderId);
  if (!normalizedOrderId) {
    throw new TranslatableError('Select a saved order before applying a discount.', 'discount.errors.selectOrder');
  }

  return {
    payload: {
      orderId: String(normalizedOrderId),
      discountType: mode,
      discountValue: discountValue(mode, valueInput),
      reason: reason.trim(),
      ...(note.trim() ? { note: note.trim() } : {}),
    },
  };
}
