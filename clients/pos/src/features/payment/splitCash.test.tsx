import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const server = vi.hoisted(() => ({
  getOrderDetail: vi.fn(),
  processPayment: vi.fn(),
  settleGiftPayment: vi.fn(),
  getGiftCardByCode: vi.fn(),
  getCurrentSession: vi.fn(),
}));
const navigate = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => server,
}));
vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
  useParams: () => ({ orderId: '700' }),
  useLocation: () => ({ state: null }),
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import { toast } from 'sonner';
import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import MultiPayment from './MultiPayment';

const refused = (statusCode: number) => Object.assign(new Error('refused'), { statusCode });

function ticket(total: number) {
  server.getOrderDetail.mockResolvedValue({
    order: {
      id: '700', orderNumber: 'ORD-700', type: 'delivery', status: 'pending',
      sessionId: '10', locationId: '1', subtotal: total, taxAmount: 0, total, items: [],
    },
  });
}

async function tender(method: 'Cash' | 'Card', amount?: string) {
  fireEvent.click(await screen.findByRole('button', { name: method }));
  if (amount) fireEvent.change(screen.getByRole('spinbutton'), { target: { value: amount } });
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
}

const finalize = () => fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
const paid = () => waitFor(() => expect(navigate).toHaveBeenCalled());
const booked = () =>
  useCashDrawerStore.getState().movements.map(({ type, amount, reason, currency }) => ({ type, amount, reason, currency }));
const cash = (amount: number) => [{ type: 'sale', amount, reason: '700', currency: undefined }];

describe('cash taken in a split payment', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetTradeDrawer();
    openTradeDrawer();
    setActiveLocationScope(1);
    server.getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
    server.processPayment.mockReset().mockResolvedValue({ message: 'ok' });
    server.settleGiftPayment.mockReset().mockResolvedValue({ orderId: '700', message: 'ok' });
  });

  afterEach(() => {
    cleanup();
    resetTradeDrawer();
    setActiveLocationScope(null);
  });

  it.each([
    { name: 'all in cash', total: 6, parts: [['Cash', '2.5'], ['Cash']], taken: 6 },
    { name: 'card and cash', total: 6, parts: [['Card', '3.5'], ['Cash']], taken: 2.5 },
    { name: 'more cash handed over than is owed', total: 6, parts: [['Card', '3.5'], ['Cash', '20']], taken: 2.5 },
    { name: 'lira', total: 895_000, parts: [['Card', '395000'], ['Cash']], taken: 500_000 },
    { name: 'parts that do not add up exactly in binary', total: 0.3, parts: [['Cash', '0.1'], ['Cash']], taken: 0.3 },
  ] as { name: string; total: number; parts: ['Cash' | 'Card', string?][]; taken: number }[])(
    'goes into the drawer: $name',
    async ({ total, parts, taken }) => {
      ticket(total);
      render(<MultiPayment />);
      for (const [method, amount] of parts) await tender(method, amount);
      finalize();
      await paid();

      expect(booked()).toEqual(cash(taken));
      expect(useCashDrawerStore.getState().expectedCash()).toBe(100 + taken);
    },
  );

  it('leaves the drawer alone when no part was cash', async () => {
    ticket(6);
    render(<MultiPayment />);
    await tender('Card');
    finalize();
    await paid();

    expect(booked()).toEqual([]);
  });

  it('books only the cash beside a gift card', async () => {
    ticket(6);
    server.getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: 4, isActive: true } });
    render(<MultiPayment />);
    fireEvent.click(await screen.findByRole('button', { name: 'Gift Card' }));
    fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
    fireEvent.click(screen.getByText('Verify'));
    await screen.findByText(/Available balance/);
    fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
    await tender('Cash');
    finalize();
    await paid();

    expect(server.settleGiftPayment).toHaveBeenCalledOnce();
    expect(booked()).toEqual(cash(2));
  });

  it('books once when the answer was lost and the cashier finalizes again', async () => {
    ticket(6);
    server.processPayment.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    render(<MultiPayment />);
    await tender('Cash');
    finalize();
    await waitFor(() => expect(toast.error).toHaveBeenCalled());
    expect(booked()).toEqual([]);

    finalize();
    await paid();

    // The same key lets the server repeat its first answer instead of refusing a paid order.
    const keys = server.processPayment.mock.calls.map((call) => call[1].headers['Idempotency-Key']);
    expect(keys).toHaveLength(2);
    expect(keys[1]).toBe(keys[0]);
    expect(booked()).toEqual(cash(6));
  });

  it('sends a changed payment under its own key after a lost answer', async () => {
    ticket(6);
    server.processPayment.mockRejectedValueOnce(new TypeError('Failed to fetch')).mockRejectedValueOnce(refused(409));
    render(<MultiPayment />);
    await tender('Cash', '2');
    await tender('Cash');
    finalize();
    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getAllByRole('button', { name: /remove/i })[0]);
    await tender('Card');
    finalize();
    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(2));

    const keys = server.processPayment.mock.calls.map((call) => call[1].headers['Idempotency-Key']);
    expect(keys[1]).not.toBe(keys[0]);
    expect(booked()).toEqual([]);
  });

  it('books nothing for a refused charge', async () => {
    ticket(6);
    server.processPayment.mockRejectedValue(refused(400));
    render(<MultiPayment />);
    await tender('Cash');
    finalize();
    await waitFor(() => expect(toast.error).toHaveBeenCalled());

    expect(booked()).toEqual([]);
  });

  it('does not book the order again after the page reloads', async () => {
    ticket(6);
    render(<MultiPayment />);
    await tender('Cash');
    finalize();
    await paid();
    cleanup();
    await useCashDrawerStore.persist.rehydrate();
    expect(booked()).toEqual(cash(6));

    navigate.mockClear();
    render(<MultiPayment />);
    await tender('Cash');
    finalize();
    await paid();
    expect(booked()).toEqual(cash(6));
  });
});
