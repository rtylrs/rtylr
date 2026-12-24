import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useCartStore } from '../../shared/stores/cartStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import HeldOrdersScreen from './HeldOrders';

const navigate = vi.hoisted(() => vi.fn());
const success = vi.hoisted(() => vi.fn());
const error = vi.hoisted(() => vi.fn());
const put = vi.hoisted(() => vi.fn());
const listHeldOrders = vi.hoisted(() => vi.fn());
const getCurrentSession = vi.hoisted(() => vi.fn());
const getOrderDetail = vi.hoisted(() => vi.fn());
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));
vi.mock('sonner', () => ({ toast: { success, error } }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ listHeldOrders, getCurrentSession, getOrderDetail }),
  createRestRouteClient: () => ({ put }),
}));

const cart = useCartStore;
const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
const confirmed = { isOk: () => true, value: { success: true } };
beforeEach(() => {
  vi.clearAllMocks();
  resetTradeDrawer();
  openTradeDrawer();
  put.mockResolvedValue(confirmed);
  getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
});
afterEach(() => {
  cleanup();
  client.clear();
  cart.getState().clearCart();
  resetTradeDrawer();
});
async function resume(extra: { locationId?: string; sessionId?: string }) {
  listHeldOrders.mockResolvedValue({ orders: [{
    id: '31', orderNumber: '31', createdAt: '2026-10-01T10:00:00Z',
    items: [{ id: '41', menuItemId: '5', name: 'Latte', unitPrice: 3, quantity: 1 }], ...extra,
  }] });
  render(<QueryClientProvider client={client}><HeldOrdersScreen /></QueryClientProvider>);
  fireEvent.click(await screen.findByRole('button', { name: 'Resume' }));
  await waitFor(() => expect(success.mock.calls.length + error.mock.calls.length).toBe(1));
}

it.each([{ sessionId: '10', locationId: '1' }, {}])('reuses a hydrated held order without detail %j', async context => {
  await resume(context);
  expect(getCurrentSession).toHaveBeenCalledOnce();
  expect(getOrderDetail).not.toHaveBeenCalled();
  expect(put).toHaveBeenCalledOnce();
  expect(put.mock.calls[0][1].sessionId).toBe(0);
  expect(cart.getState().serverOrderId).toBe(31);
  expect(navigate).toHaveBeenCalledWith('/');
});

it.each(['session', 'location', 'close'])('keeps a held order intact after a conflicting %s', async change => {
  if (change === 'close') useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 3 });
  await resume({ sessionId: change === 'session' ? '12' : '10', locationId: change === 'location' ? '3' : '1' });
  expect(put).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
  expect(cart.getState().items).toEqual([]);
});

it('preserves a new cart started while resuming a held order', async () => {
  put.mockImplementationOnce(async () => {
    cart.getState().addItem({ productId: 2, name: 'Tea', unitPrice: 1 });
    return confirmed;
  });
  await resume({ sessionId: '10', locationId: '1' });
  expect(put).toHaveBeenCalledOnce();
  expect(navigate).not.toHaveBeenCalled();
  expect(cart.getState().items[0].name).toBe('Tea');
  expect(cart.getState().serverOrderId).toBeNull();
});
