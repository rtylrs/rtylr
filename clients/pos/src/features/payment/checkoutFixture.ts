import { writeTenantItem } from '@voxire/api';
import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';

export function saveTestCart(cart: { localOrderId: string | null; items: unknown[]; serverOrderId: number | null }) {
  setActiveLocationScope(1);
  const { localOrderId, items, serverOrderId } = cart;
  writeTenantItem('pos-active-cart', JSON.stringify({ state: { localOrderId, items, serverOrderId } }), {
    getScopeParts: () => [1],
  });
}
