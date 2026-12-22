import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { TranslatableError } from '../../shared/utils/translatableError';

// Only cash and card are supported as the recorded method for a legacy gift mix.
// Tips are folded into the tender total and cannot be recorded safely after a separate debit.
export function checkLegacyGift(method: string, order?: Order, tip = 0) {
  if (tip !== 0 || (method !== 'cash' && method !== 'card') || order?.sessionId !== '0') {
    throw new TranslatableError('Gift card payment unavailable for this sale', 'payment.giftCard.paymentUnavailable');
  }
}
