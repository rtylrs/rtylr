import { cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ getCurrentSession }),
}));

import { DrawerTradeError } from '../close-session/drawerTrade';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useCartStore } from '../../shared/stores/cartStore';
import { useOrderTrade } from './useOrderTrade';

beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  useCartStore
    .getState()
    .replaceItemsFromProducts([{ productId: 3, name: 'Coffee', unitPrice: 4 }]);
  getCurrentSession.mockResolvedValue({
    hasOpenSession: true,
    session: { id: '10', locationId: '1' },
  });
});
afterEach(() => {
  cleanup();
  useCartStore.getState().clearCart();
  resetTradeDrawer();
});

/** Leaves the screen while the server is answering. */
async function leaveWhileSending(mode: 'checkout' | 'ticket' | 'refund', kind?: 'offline') {
  const { result, unmount } = renderHook(() => useOrderTrade(mode, '601'));
  return result.current.run(
    ({ settle }) =>
      settle(async () => {
        unmount();
        return 'sent';
      }, kind),
    kind === 'offline'
  );
}

it.each(['checkout', 'ticket'] as const)('finishes a %s after its screen is gone', async (mode) => {
  await expect(leaveWhileSending(mode)).resolves.toBe('sent');
});

it('still needs the screen for a refund', async () => {
  await expect(leaveWhileSending('refund')).rejects.toBeInstanceOf(DrawerTradeError);
});

it('does not take a sale saved offline for a payment', async () => {
  await expect(leaveWhileSending('checkout', 'offline')).rejects.toBeInstanceOf(DrawerTradeError);
});
