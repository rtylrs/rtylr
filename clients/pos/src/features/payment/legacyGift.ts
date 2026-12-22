import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { TranslatableError } from '../../shared/utils/translatableError';

// Only cash and card are supported as the recorded method for a legacy gift mix.
// A drawer close could also invalidate the charge after a separate debit.
export function checkLegacyGift(method: string, order?: Order) {
  if ((method !== 'cash' && method !== 'card') || order?.sessionId !== '0') {
    throw new TranslatableError('Gift card payment unavailable for this sale', 'payment.giftCard.paymentUnavailable');
  }
}
