import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const createOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
  warning: vi.fn(),
}));

import { saveTestCart } from './checkoutFixture';
import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';

const cart = vi.hoisted(() => ({
  localOrderId: 'cart-1',
  items: [] as Array<Record<string, unknown>>,
  subtotal: (): number => 14,
  taxTotal: (): number => 0,
  discountTotal: (): number => 0,
  total: (): number => 14,
  tipAmount: 0,
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  removeItem: vi.fn(),
  customerId: null as number | null,
  customerName: null as string | null,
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
      features: { tables: false, cashDrawer: false, giftCards: false },
    }),
}));
vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: unknown) => unknown) => selector({ add: vi.fn() }),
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

describe('Payment unresolved item price handling', () => {
  beforeEach(() => {
    cart.items = [
      {
        id: 'line-valid',
        lineId: 'line-valid',
        productId: 10,
        name: 'House Espresso',
        unitPrice: 5,
        price: 5,
        quantity: 1,
        modifiers: [],
        discountPct: 0,
        discountAmount: 0,
        taxRate: 0,
        status: 'pending',
      },
      {
        id: 'line-foreign',
        lineId: 'line-foreign',
        productId: 999,
        name: 'Business B Cake',
        unitPrice: 9,
        price: 9,
        quantity: 1,
        modifiers: [],
        discountPct: 0,
        discountAmount: 0,
        taxRate: 0,
        status: 'pending',
      },
    ];
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('names the failing item from structured error IDs and removes it on one click', async () => {
    createOrder.mockRejectedValue({
      statusCode: 400,
      json: {
        code: 'unresolved_item_price',
        message: 'Item price could not be resolved',
        failing_menu_item_ids: [999],
      },
    });

    saveTestCart(cart);
    render(<Payment />);
    fireEvent.click(screen.getByText('Cash'));
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '20' } });
    fireEvent.click(screen.getByText(/Confirm Payment/));

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('Item price could not be resolved');
    expect(alert.textContent).toContain('Business B Cake');
    expect(alert.textContent).not.toContain('House Espresso');

    fireEvent.click(screen.getByRole('button', { name: 'Remove item from cart' }));
    await waitFor(() => {
      expect(cart.removeItem).toHaveBeenCalledTimes(1);
      expect(cart.removeItem).toHaveBeenCalledWith('line-foreign');
    });
  });
});
