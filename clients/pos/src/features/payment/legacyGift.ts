import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { TranslatableError } from '../../shared/utils/translatableError';

// Until gift and payment settle atomically, a drawer payment can fail after a debit.
export function checkLegacyGift(order?: Order) {
  if (order?.sessionId !== '0') {
    throw new TranslatableError('Gift card payment unavailable for this drawer', 'payment.giftCard.drawerUnavailable');
  }
}
