/** The real payment page, cart and router. Only the ticket and the printer answer when the test says so. */
import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const server = vi.hoisted(() => ({
  createOrder: vi.fn(),
  processPayment: vi.fn(),
  openOrderTicket: vi.fn(),
  getCurrentSession: vi.fn(),
}));
const hardware = vi.hoisted(() => ({ printReceiptAndOpenDrawer: vi.fn(), openDrawer: vi.fn() }));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn() }));
const earnPoints = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => server,
}));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('./paymentHardware', () => hardware);
vi.mock('../loyalty/loyaltyWorkflow', () => ({ earnPointsAfterPayment: earnPoints }));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { useCartStore } from '../../shared/stores/cartStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import Payment from './index';

/** An answer that comes when the test says so. */
function later<T>() {
  let answer!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    answer = resolve;
  });
  return { promise, answer: (value: T) => act(async () => answer(value)) };
}

const cart = () => useCartStore.getState();
const where = () => screen.getByTestId('where').textContent;
const Where = () => <span data-testid="where">{useLocation().pathname}</span>;
let orderId = 700;
let ticket: ReturnType<typeof later<{ publicToken: string }>>;
let print: ReturnType<typeof later<{ kind: string; error?: string }>>;

beforeEach(() => {
  vi.clearAllMocks();
  resetTradeDrawer();
  openTradeDrawer();
  setActiveLocationScope(1);
  useSettingsStore.setState((state) => ({
    features: { ...state.features, cashDrawer: true, tables: false, tips: false },
    printer: { ...state.printer, name: 'Front', cashDrawerKick: true },
  }));
  useReceiptsStore.getState().clear();
  useOfflineQueueStore.setState({ queue: [] });
  cart().newOrder();
  cart().addItem({ productId: 1, name: 'Flat white', unitPrice: 5 } as never);
  // A ticket is asked for once per order.
  orderId += 1;
  ticket = later();
  print = later();
  server.getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  server.createOrder.mockResolvedValue({ orderId: String(orderId), orderNumber: 'ORD-20261230-0042' });
  server.processPayment.mockResolvedValue({ message: 'ok' });
  server.openOrderTicket.mockReturnValue(ticket.promise);
  hardware.printReceiptAndOpenDrawer.mockReturnValue(print.promise);
  hardware.openDrawer.mockResolvedValue({ kind: 'ok' });
  earnPoints.mockResolvedValue({ earned: 5, newTotal: null });
});
afterEach(() => {
  cleanup();
  resetTradeDrawer();
  setActiveLocationScope(null);
});

function openPayment() {
  render(
    <MemoryRouter initialEntries={['/payment']}>
      <Where />
      <Routes>
        <Route path="/payment" element={<Payment />} />
        <Route path="*" element={null} />
      </Routes>
    </MemoryRouter>
  );
}

async function pay(method: 'cash' | 'card') {
  openPayment();
  if (method === 'cash') {
    fireEvent.click(screen.getByText('Cash'));
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '10' } });
  } else {
    fireEvent.click(screen.getByText(/attest that you took this card payment/));
  }
  fireEvent.click(await screen.findByRole('button', { name: /Confirm Payment/ }));
  await waitFor(() => expect(cart().items).toHaveLength(0));
}

describe('after a payment went through', () => {
  it.each([
    ['cash', true],
    ['card', false],
  ] as const)('waits for the ticket and the printer, then shows the receipt (%s)', async (method, kickDrawer) => {
    await pay(method);
    expect(where()).toBe('/payment');
    expect(screen.getByRole('status').textContent).toBe('Processing…');

    await ticket.answer({ publicToken: 'abc' });
    await waitFor(() => expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledOnce());
    expect(hardware.printReceiptAndOpenDrawer.mock.calls[0][0]).toMatchObject({ total: 5, orderNumber: '42', kickDrawer });
    expect(where()).toBe('/payment');

    await print.answer({ kind: 'ok' });
    await waitFor(() => expect(where()).toBe('/receipt'));
    expect(toastMock.success).toHaveBeenCalledOnce();
    expect(server.processPayment).toHaveBeenCalledOnce();
  });

  it.each([
    [
      'an order at a table',
      () => {
        useSettingsStore.setState((state) => ({ features: { ...state.features, tables: true } }));
        useCartStore.setState({ orderType: 'dine_in', tableId: 3 });
      },
    ],
    ['a sale kept without a connection', () => server.createOrder.mockRejectedValue(new TypeError('Failed to fetch'))],
  ])('prints, opens the drawer and shows the receipt for %s', async (_sale, arrange) => {
    arrange();
    await pay('cash');
    await waitFor(() => expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledOnce());
    expect(hardware.printReceiptAndOpenDrawer.mock.calls[0][0]).toMatchObject({ total: 5, kickDrawer: true });
    expect(server.openOrderTicket).not.toHaveBeenCalled();
    expect(where()).toBe('/payment');

    await print.answer({ kind: 'ok' });
    await waitFor(() => expect(where()).toBe('/receipt'));
  });

  it('opens the drawer and says so when the receipt did not print', async () => {
    await pay('cash');
    await ticket.answer({ publicToken: 'abc' });
    await print.answer({ kind: 'print_failed', error: 'no paper' });
    await waitFor(() => expect(where()).toBe('/receipt'));
    expect(hardware.openDrawer).toHaveBeenCalledOnce();
    expect(toastMock.warning).toHaveBeenCalledOnce();
  });

  it('prints nothing when the register was closed meanwhile, and goes back to the sale', async () => {
    await pay('cash');
    act(() => useRegisterSessionStore.getState().setActiveSession(null));
    await ticket.answer({ publicToken: 'abc' });
    await waitFor(() => expect(where()).toBe('/'));
    expect(hardware.printReceiptAndOpenDrawer).not.toHaveBeenCalled();
  });
});

it('goes back to the sale when the cart is emptied without a payment', async () => {
  openPayment();
  act(() => cart().newOrder());
  await waitFor(() => expect(where()).toBe('/'));
  expect(server.createOrder).not.toHaveBeenCalled();
});
