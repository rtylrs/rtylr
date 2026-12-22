import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const createOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const openOrderTicket = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn() }));
const addReceipt = vi.hoisted(() => vi.fn());
const printReceipt = vi.hoisted(() => vi.fn());
const settings = vi.hoisted(() => ({ tables: false }));

import { saveTestCart } from './checkoutFixture';
import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';

const cart = vi.hoisted(() => ({
  localOrderId: 'cart-1',
  items: [] as unknown[],
  subtotal: (): number => 4,
  taxTotal: (): number => 0,
  discountTotal: (): number => 0,
  total: (): number => 4,
  tipAmount: 0,
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  customerId: null,
  customerName: null,
  orderType: 'takeaway',
  tableId: null as number | null,
  notes: '',
  kitchenNotes: '',
  serverOrderId: null as number | null,
  orderNumber: null,
  setServerOrderId: vi.fn(),
}));

const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'SessionServiceClient' ? { getCurrentSession } :
    client.name === 'OrderPaymentServiceClient'
      ? { processPayment }
      : client.name === 'PagerServiceClient'
        ? { openOrderTicket }
        : { createOrder },
}));
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('motion/react', () => ({
  motion: new Proxy(
    {},
    {
      get: (_t, tag: string) =>
        ({ children, initial: _i, animate: _a, ...rest }: Record<string, unknown>) =>
          React.createElement(tag, rest, children as React.ReactNode),
    },
  ),
}));
vi.mock('qrcode', () => ({ default: { toCanvas: vi.fn(() => Promise.resolve()) } }));
vi.mock('./paymentHardware', () => ({ printReceiptAndOpenDrawer: printReceipt, openDrawer: vi.fn() }));
vi.mock('../loyalty/loyaltyWorkflow', () => ({ earnPointsAfterPayment: vi.fn(() => Promise.resolve(null)) }));
vi.mock('../orders/orderCompatWorkflow', () => ({
  buildOrderCompatPayload: vi.fn(),
  buildResumeOrderPayload: vi.fn(),
  createOrderCompat: vi.fn(),
  requiresCompatOrder: () => false,
  persistResumedOrder: vi.fn(() => Promise.resolve()),
}));
vi.mock('../../shared/stores/cartStore', async original => ({
  useCartStore: Object.assign((selector: (s: typeof cart) => unknown) => selector(cart), {
    getState: () => cart,
    persist: (await original<typeof import('../../shared/stores/cartStore')>()).useCartStore.persist,
  }),
}));
vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      printer: { name: 'Default', cashDrawerKick: false, drawerPin: 2 },
      business: { name: 'Two Shots' },
      features: { tables: settings.tables, cashDrawer: false },
    }),
}));
vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: Record<string, unknown>) => unknown) => selector({ add: addReceipt }),
}));

import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  cart.serverOrderId = null;
  cart.setServerOrderId.mockImplementation((id: number) => { cart.serverOrderId = id; saveTestCart(cart); });
  cart.newOrder.mockImplementation(() => { cart.serverOrderId = null; saveTestCart(cart); });
});
afterEach(() => { cleanup(); resetTradeDrawer(); setActiveLocationScope(null); });

import Payment from './index';

let nextOrderId = 600;

async function payByCard(): Promise<void> {
  saveTestCart(cart);
  render(<Payment />);
  fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
  fireEvent.click(await screen.findByRole('button', { name: /Confirm Payment ·/ }));
  await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipt'));
}

beforeEach(() => {
  vi.clearAllMocks();
  settings.tables = false;
  Object.assign(cart, {
    items: [
      {
        lineId: '1::', id: '1::', productId: 1, name: 'Flat white', unitPrice: 4, price: 4,
        quantity: 1, modifiers: [], discountPct: 0, discountAmount: 0, taxRate: 0,
        status: 'pending', notes: '',
      },
    ],
    orderType: 'takeaway',
    tableId: null,
  });
  // A fresh server id per test: tickets are cached per order for the session.
  nextOrderId += 1;
  createOrder.mockResolvedValue({ orderId: String(nextOrderId), orderNumber: 'ORD-20261201-0042' });
  processPayment.mockResolvedValue({ message: 'ok' });
  printReceipt.mockResolvedValue({ kind: 'ok' });
  openOrderTicket.mockResolvedValue({ publicToken: 'tok-pos' });
});

afterEach(() => cleanup());

describe('Rennili at checkout', () => {
  it('opens the ticket for a takeaway order and prints its QR with the short number', async () => {
    await payByCard();

    expect(openOrderTicket).toHaveBeenCalledWith({ orderId: String(nextOrderId) });
    expect(addReceipt.mock.calls[0][0]).toMatchObject({
      orderNumber: 'ORD-20261201-0042',
      counterTicketOrderId: String(nextOrderId),
    });
    expect(printReceipt.mock.calls[0][0]).toMatchObject({
      orderNumber: '42',
      fullOrderNumber: 'ORD-20261201-0042',
      renniliUrl: 'https://rennili.rtylr.com/t/tok-pos',
    });
  });

  it('prints the order note and keeps it on the receipt', async () => {
    cart.notes = 'Ring twice [Held: table 4]';
    await payByCard();
    cart.notes = '';

    expect(addReceipt.mock.calls[0][0]).toMatchObject({ note: 'Ring twice' });
    expect(printReceipt.mock.calls[0][0]).toMatchObject({ orderNote: 'Ring twice' });
  });

  it('treats a dine-in order without a table as self-service', async () => {
    cart.orderType = 'dine_in';
    await payByCard();

    expect(openOrderTicket).toHaveBeenCalledTimes(1);
  });

  it.each([
    ['a dine-in table order', () => Object.assign(cart, { orderType: 'dine_in', tableId: 4 })],
    ['a delivery order', () => Object.assign(cart, { orderType: 'delivery' })],
  ])('gives %s no QR', async (_kind, arrange) => {
    settings.tables = true;
    arrange();
    await payByCard();

    expect(openOrderTicket).not.toHaveBeenCalled();
    expect(addReceipt.mock.calls[0][0].counterTicketOrderId).toBeUndefined();
    expect(printReceipt.mock.calls[0][0].renniliUrl).toBeUndefined();
  });

  it('prints and finishes quietly when the venue has counter order QRs off', async () => {
    openOrderTicket.mockRejectedValue(Object.assign(new Error('off'), { statusCode: 409 }));
    await payByCard();

    expect(printReceipt.mock.calls[0][0].renniliUrl).toBeUndefined();
    expect(toastMock.error).not.toHaveBeenCalled();
  });
});
