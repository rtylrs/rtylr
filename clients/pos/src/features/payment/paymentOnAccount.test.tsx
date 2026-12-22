import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const flag = vi.hoisted(() => ({ onAccount: true }));
const due = vi.hoisted(() => ({ total: 14 }));

const createOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
  warning: vi.fn(),
}));

const cart = vi.hoisted(() => ({
  localOrderId: 'sale-101',
  items: [
    {
      id: 'line-1',
      lineId: 'line-1',
      productId: 10,
      name: 'House Espresso',
      unitPrice: 14,
      price: 14,
      quantity: 1,
      modifiers: [],
      discountPct: 0,
      discountAmount: 0,
      taxRate: 0,
      status: 'pending',
    },
  ] as Array<Record<string, unknown>>,
  subtotal: (): number => due.total,
  taxTotal: (): number => 0,
  discountTotal: (): number => 0,
  total: (): number => due.total,
  tipAmount: 0,
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  removeItem: vi.fn(),
  customerId: 5 as number | null,
  customerName: 'Rania' as string | null,
  orderType: 'takeaway',
  tableId: null as number | null,
  notes: '',
  kitchenNotes: '',
  serverOrderId: null as number | null,
  orderNumber: null as string | null,
  setServerOrderId: vi.fn(),
}));

const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'SessionServiceClient' ? { getCurrentSession } :
    client.name === 'OrderPaymentServiceClient'
      ? { processPayment }
      : { createOrder },
}));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.onAccount,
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
        ({ children, ...rest }: Record<string, unknown>) => {
          const Tag = tag as keyof React.JSX.IntrinsicElements;
          return React.createElement(Tag, rest, children as React.ReactNode);
        },
    },
  ),
}));
vi.mock('qrcode', () => ({ default: { toCanvas: vi.fn(() => Promise.resolve()) } }));
vi.mock('./paymentHardware', () => ({
  printReceiptAndOpenDrawer: vi.fn(),
  openDrawer: vi.fn(),
}));
vi.mock('../loyalty/loyaltyWorkflow', () => ({
  earnPointsAfterPayment: vi.fn(() => Promise.resolve(null)),
}));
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
  useSettingsStore: (selector: (s: unknown) => unknown) =>
    selector({
      printer: { cashDrawerKick: false },
      business: { name: 'Cafe A' },
      features: { tables: false, cashDrawer: false, giftCards: true },
    }),
}));
vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: unknown) => unknown) => selector({ add: vi.fn() }),
}));

import { saveTestCart } from './checkoutFixture';
import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  cart.serverOrderId = null;
  saveTestCart(cart);
  createOrder.mockReset().mockResolvedValue({ orderId: '500' });
  processPayment.mockReset().mockResolvedValue({ message: 'Payment processed' });
  cart.setServerOrderId.mockImplementation((id: number) => { cart.serverOrderId = id; saveTestCart(cart); });
  cart.newOrder.mockImplementation(() => { cart.serverOrderId = null; saveTestCart(cart); });
});
afterEach(() => { cleanup(); setActiveLocationScope(null); resetTradeDrawer(); });

import Payment from './index';

function confirmButton(): HTMLElement {
  const button = screen.getAllByRole('button').find((b) => /^Put .+ on account$/.test(b.textContent ?? ''));
  if (!button) throw new Error('no on account confirm button');
  return button;
}

describe('Payment on account', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it.each([
    ['customerId', 6], ['customerName', 'Jana'], ['tableId', 4], ['tipAmount', 8],
    ['orderDiscount', { amount: 3 }], ['notes', 'Changed'], ['kitchenNotes', 'Extra'],
    ['orderType', 'delivery'], ['branchId', 2], ['employeeId', 9], ['terminalId', 4],
  ] as const)('blocks a prior edit to %s in another tab before creating or charging', async (key, value) => {
    due.total = 14;
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'On account' }));
    saveTestCart({ ...cart, [key]: value });
    createOrder.mockRejectedValueOnce({ statusCode: 403 });
    fireEvent.click(confirmButton());
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(createOrder).not.toHaveBeenCalled();
    expect(processPayment).not.toHaveBeenCalled();
    expect(cart.newOrder).not.toHaveBeenCalled();
  });

  it('charges the rendered customer when the full checkout still matches', async () => {
    due.total = 14;
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'On account' }));
    fireEvent.click(confirmButton());
    await waitFor(() => expect(processPayment).toHaveBeenCalledOnce());
    expect(createOrder.mock.calls[0][0].customerId).toBe('5');
    expect(processPayment.mock.calls[0][0].paymentMethod).toBe('on_account');
  });

  it('refuses an order owing nothing before it reaches the server', () => {
    due.total = 0;
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'On account' }));
    expect(screen.getByRole('alert').textContent).toBe(
      'This order owes nothing, so there is nothing to put on account.',
    );
    expect(confirmButton()).toHaveProperty('disabled', true);
  });

  it('lets an order that owes something go on the customer account', () => {
    due.total = 14;
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'On account' }));
    expect(screen.queryByRole('alert')).toBeNull();
    expect(confirmButton()).toHaveProperty('disabled', false);
  });
});
