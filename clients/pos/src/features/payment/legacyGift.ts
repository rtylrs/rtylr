import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { TranslatableError } from '../../shared/utils/translatableError';

// The legacy endpoint cannot record a gift card as the payment method.
// A drawer close could also invalidate the charge after a separate debit.
export function checkLegacyGift(method: string, order?: Order) {
  if (method === 'gift_card' || order?.sessionId !== '0') {
    throw new TranslatableError('Gift card payment unavailable for this sale', 'payment.giftCard.paymentUnavailable');
  }
}
