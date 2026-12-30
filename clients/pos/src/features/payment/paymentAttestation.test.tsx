/**
 * Two money defects live on this screen.
 *
 * 1. There is no terminal or payment-provider integration, so card/QR sales are
 *    recorded on the operator's word alone. The Charge button must therefore
 *    stay disabled until the operator explicitly attests, the screen must say
 *    the sale is operator-attested rather than verified, and an attestation
 *    must not survive a change of method or amount.
 * 2. A tip cannot be represented in the payment contract, so charging one books
 *    it as `change_due` server-side. The charge sent to the server must equal
 *    the tip-free order total the server will compute, never more.
 */
import React from 'react';
import { setTestBusinessToken } from '../../test/tokenHelper';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { closeSessionWithFallback } from '../close-session/closeSessionWorkflow';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
const getOrderDetail = vi.hoisted(() => vi.fn());
const persist = vi.hoisted(() => vi.fn(async () => undefined));
const getGiftCardByCode = vi.hoisted(() => vi.fn());
const settleGiftPayment = vi.hoisted(() => vi.fn());
const combo = vi.hoisted(() => ({ enabled: false, create: vi.fn() }));
const createOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
  warning: vi.fn(),
}));
const recordCashSale = vi.hoisted(() => vi.fn());
const addReceipt = vi.hoisted(() => vi.fn());
const enqueue = vi.hoisted(() => vi.fn());
const printReceipt = vi.hoisted(() => vi.fn());
const openDrawer = vi.hoisted(() => vi.fn());

import { saveTestCart } from './checkoutFixture';
import { posLocationStorage, setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';

const cart = vi.hoisted(() => ({
  localOrderId: 'cart-1',
  items: [] as unknown[],
  subtotal: (): number => 0,
  taxTotal: (): number => 0,
  discountTotal: (): number => 0,
  total: (): number => 0,
  tipAmount: 0 as number,
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  customerId: null as number | null,
  customerName: null as string | null,
  orderType: 'dine_in',
  tableId: null as number | null,
  notes: '',
  kitchenNotes: '',
  serverOrderId: null as number | null,
  setServerOrderId: vi.fn(),
}));

const activeCart = vi.hoisted(() => ({ current: cart }));
const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'PagerServiceClient' ? { openOrderTicket: async () => ({}) } :
    client.name === 'SessionServiceClient' ? { getCurrentSession } :
    client.name === 'GiftCardServiceClient' ? { getGiftCardByCode } :
    client.name === 'GiftPaymentServiceClient' ? { settleGiftPayment } :
    client.name === 'OrderPaymentServiceClient'
      ? { processPayment }
      : { createOrder, getOrderDetail },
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
  printReceiptAndOpenDrawer: printReceipt,
  openDrawer,
}));

vi.mock('../loyalty/loyaltyWorkflow', () => ({
  earnPointsAfterPayment: vi.fn(() => Promise.resolve(null)),
}));

vi.mock('../orders/orderCompatWorkflow', () => ({
  buildOrderCompatPayload: (payload: unknown) => payload,
  buildResumeOrderPayload: vi.fn(),
  createOrderCompat: combo.create,
  requiresCompatOrder: () => combo.enabled,
  persistResumedOrder: persist,
}));

vi.mock('../../shared/stores/cartStore', async original => ({
  useCartStore: Object.assign((selector: (s: typeof cart) => unknown) => selector(activeCart.current), {
    getState: () => activeCart.current,
    persist: (await original<typeof import('../../shared/stores/cartStore')>()).useCartStore.persist,
  }),
}));

vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      printer: { name: 'Default', copies: 1, cashDrawerKick: false, drawerPin: 2 },
      business: { name: 'Test Cafe' },
      features: { tables: false, cashDrawer: false, tips: true, giftCards: true },
    }),
}));

vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ add: addReceipt }),
}));

import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
beforeEach(() => {
  resetTradeDrawer();
  activeCart.current = cart;
  openTradeDrawer();
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  cart.serverOrderId = null;
  cart.setServerOrderId.mockImplementation((id: number) => { cart.serverOrderId = id; saveTestCart(cart); });
  cart.newOrder.mockImplementation(() => { cart.serverOrderId = null; saveTestCart(cart); });
  useCashDrawerStore.setState({ recordCashSale });
  useOfflineQueueStore.setState({ enqueue });
});
afterEach(() => { cleanup(); resetTradeDrawer(); setActiveLocationScope(null); });

import Payment from './index';

const burger = {
  lineId: '1::',
  id: '1::',
  productId: 1,
  name: 'Burger',
  unitPrice: 20,
  price: 20,
  quantity: 1,
  modifiers: [],
  discountPct: 0,
  discountAmount: 0,
  taxRate: 0.08,
  status: 'pending' as const,
  notes: '',
};

/** $20.00 burger + 8% tax = $21.60 due. */
function seedCart({ storedTip = 0 }: { storedTip?: number } = {}) {
  cart.items = [burger];
  cart.subtotal = () => 20;
  cart.taxTotal = () => 1.6;
  cart.discountTotal = () => 0;
  cart.total = () => 21.6 + storedTip;
  cart.tipAmount = storedTip;
  cart.serverOrderId = null;
  saveTestCart(cart);
}

const chargeButton = () =>
  screen.getByRole('button', { name: /Confirm Payment ·/ }) as HTMLButtonElement;

const selectMethod = (label: string) => fireEvent.click(screen.getByText(label));

beforeEach(() => {
  vi.clearAllMocks();
  seedCart();
  persist.mockReset();
  combo.enabled = false;
  cart.localOrderId = 'cart-1';
  saveTestCart(cart);
  settleGiftPayment.mockReset();
  getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', isActive: true, currentBalance: 50 } });
  getOrderDetail.mockReset().mockImplementation(async () => ({
    order: { id: '500', sessionId: '10', locationId: '1', total: cart.total() - cart.tipAmount },
  }));
  createOrder.mockReset().mockResolvedValue({ orderId: '500' });
  processPayment.mockReset().mockResolvedValue({ message: 'Payment processed' });
  printReceipt.mockResolvedValue({ kind: 'ok' });
});

afterEach(() => cleanup());

describe('card/QR payment requires an explicit operator attestation', () => {
  it('keeps Charge disabled for a card tender until the operator attests', async () => {
    render(<Payment />);
    // Card is the default tender and used to be chargeable immediately.
    expect(chargeButton().disabled).toBe(true);

    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));

    await waitFor(() => expect(chargeButton().disabled).toBe(false));
  });

  it('tells the cashier the sale is operator-attested, not provider-verified', () => {
    render(<Payment />);
    expect(
      screen.getByText(/No card terminal or payment provider is connected/),
    ).toBeTruthy();
    expect(screen.getByText(/Operator-attested\. No terminal or provider confirms/)).toBeTruthy();
  });

  it('voids the card attestation when the cashier switches tender and comes back', async () => {
    render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));

    selectMethod('Cash');
    selectMethod('Card');

    await waitFor(() => expect(chargeButton().disabled).toBe(true));
  });

  it('voids the attestation when the order amount changes', async () => {
    render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));

    // The order grows while the cashier is on the cash screen (e.g. an item is
    // rung in). The old attestation was for a different amount and must not hold.
    cart.taxTotal = () => 2.4;
    cart.total = () => 22.4;
    selectMethod('Cash');
    selectMethod('Card');

    await waitFor(() => expect(chargeButton().disabled).toBe(true));
  });

  it('keeps Charge disabled for QR until the operator attests, and never says "confirmed"', async () => {
    render(<Payment />);
    selectMethod('QR Pay');
    expect(chargeButton().disabled).toBe(true);
    expect(screen.queryByText('Confirm payment')).toBeNull();

    fireEvent.click(screen.getByText('I checked this payment elsewhere'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));
    expect(screen.getByText('Attested paid')).toBeTruthy();
  });

  it('sends the attested card amount to the server', async () => {
    render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));

    fireEvent.click(chargeButton());

    await waitFor(() => expect(processPayment).toHaveBeenCalledTimes(1));
    expect(processPayment).toHaveBeenCalledWith(
      {
        orderId: '500',
        paymentMethod: 'card',
        amountPaid: 21.6,
      },
      // Required on this route: the server answers 428 without it, and dedups
      // the retry on it.
      expect.objectContaining({ headers: { 'Idempotency-Key': expect.any(String), 'X-Business-Id': '101' } }),
    );
  });

  it('charges once when the button is double-tapped', async () => {
    render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));

    // Both taps land before the disabled attribute is committed, and the label
    // has already flipped to "Processing…", so the same node is clicked twice.
    // `processing` state cannot stop that; the second tap must be refused
    // synchronously, because two checkouts are two orders and two charges.
    const button = chargeButton();
    fireEvent.click(button);
    fireEvent.click(button);

    await waitFor(() => expect(processPayment).toHaveBeenCalledTimes(1));
    expect(createOrder).toHaveBeenCalledTimes(1);
  });

  it('sends a different key for a second, separate sale', async () => {
    const { unmount } = render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));
    fireEvent.click(chargeButton());
    await waitFor(() => expect(processPayment).toHaveBeenCalledTimes(1));
    unmount();

    seedCart();
    render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));
    fireEvent.click(chargeButton());
    await waitFor(() => expect(processPayment).toHaveBeenCalledTimes(2));

    const keys = processPayment.mock.calls.map((call) => (call[1] as { headers: Record<string, string> }).headers['Idempotency-Key']);
    expect(keys[0]).not.toBe(keys[1]);
  });

  it('never reaches the API for an unattested card tender', async () => {
    render(<Payment />);
    expect(chargeButton().disabled).toBe(true);

    // A double-tap burst that lands before the disabled attribute is committed
    // must still not create or charge an order.
    fireEvent.click(chargeButton());
    fireEvent.click(chargeButton());

    await Promise.resolve();
    expect(createOrder).not.toHaveBeenCalled();
    expect(processPayment).not.toHaveBeenCalled();
  });
});

describe('a tip can never be charged as change', () => {
  it('offers no tip control on the checkout screen', () => {
    render(<Payment />);
    expect(screen.queryByText('Tip')).toBeNull();
  });

  it('charges the tip-free total even when the cart carries a stored tip', async () => {
    // A resumed held order restores its tip into the cart, and `total()`
    // includes it. Charging `total()` would inflate amount_paid by the tip and
    // the server would store the difference as change_due.
    seedCart({ storedTip: 4 });
    render(<Payment />);
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
    await waitFor(() => expect(chargeButton().disabled).toBe(false));

    fireEvent.click(chargeButton());

    await waitFor(() => expect(processPayment).toHaveBeenCalledTimes(1));
    expect(processPayment).toHaveBeenCalledWith(
      {
        orderId: '500',
        paymentMethod: 'card',
        amountPaid: 21.6,
      },
      expect.objectContaining({ headers: { 'Idempotency-Key': expect.any(String), 'X-Business-Id': '101' } }),
    );
  });
});

const reserveClose = () => useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1 });

async function submitCard() {
  render(<Payment />);
  fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
  await waitFor(() => expect(chargeButton().disabled).toBe(false));
  fireEvent.click(chargeButton());
}

it.each(['create', 'charge', 'resume', 'after resume', 'wrong drawer', 'wrong branch', 'no detail'])(
  'blocks checkout before a conflicting write (%s)', async phase => {
    if (phase === 'create') reserveClose();
    else if (phase === 'charge') {
      getCurrentSession.mockResolvedValueOnce({ hasOpenSession: true, session: { id: '10', locationId: '1' } })
        .mockImplementationOnce(async () => {
          reserveClose();
          return { hasOpenSession: true, session: { id: '10', locationId: '1' } };
        });
    } else {
      cart.serverOrderId = 500;
      saveTestCart(cart);
      if (phase === 'resume') getOrderDetail.mockImplementationOnce(async () => {
        reserveClose();
        return { order: { id: '500', sessionId: '10', locationId: '1' } };
      });
      if (phase === 'after resume') persist.mockImplementationOnce(async () => { reserveClose(); });
      if (phase === 'wrong drawer') getOrderDetail.mockResolvedValueOnce({ order: { id: '500', sessionId: '11' } });
      if (phase === 'wrong branch') getOrderDetail.mockResolvedValueOnce({ order: { id: '500', locationId: '2' } });
      if (phase === 'no detail') getOrderDetail.mockRejectedValueOnce(new Error('Offline'));
    }
    await submitCard();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(createOrder).toHaveBeenCalledTimes(phase === 'charge' ? 1 : 0);
    if (phase === 'charge') expect(cart.serverOrderId).toBe(500);
    expect(persist).toHaveBeenCalledTimes(phase === 'after resume' ? 1 : 0);
    expect(processPayment).not.toHaveBeenCalled();
    expect(enqueue).not.toHaveBeenCalled();
    expect(addReceipt).not.toHaveBeenCalled();
    expect(cart.clearCart).not.toHaveBeenCalled();
  }
);

it.each([false, true])('preserves a trusted offline sale only while its drawer remains clear (%s)', async closing => {
  getCurrentSession.mockRejectedValue(new TypeError('Failed to fetch'));
  createOrder.mockImplementationOnce(async () => {
    if (closing) reserveClose();
    throw new TypeError('Failed to fetch');
  });
  render(<Payment />);
  selectMethod('Cash');
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '25' } });
  fireEvent.click(chargeButton());
  await waitFor(() => expect(closing ? toastMock.error : navigate).toHaveBeenCalled());
  expect(enqueue).toHaveBeenCalledTimes(closing ? 0 : 1);
  expect(recordCashSale).toHaveBeenCalledTimes(closing ? 0 : 1);
  if (!closing) {
    expect(enqueue).toHaveBeenCalledWith(expect.objectContaining({ sessionId: '10' }),
      expect.objectContaining({ businessId: '101', sessionId: 10 }));
    expect(localStorage.getItem('pos-drawer-movement:101:10')).toBeTruthy();
  }
  expect(processPayment).not.toHaveBeenCalled();
});

it.each(['PIN', 'session', 'tenant'])('does not finish checkout on a replacement %s', async change => {
  processPayment.mockImplementationOnce(async () => {
    if (change === 'PIN') openTradeDrawer(10, '9');
    else if (change === 'tenant') openTradeDrawer(10, '3', 1, 'changed', 202);
    else openTradeDrawer(11);
    return { message: 'ok' };
  });
  await submitCard();
  await waitFor(() => expect(processPayment).toHaveBeenCalledOnce());
  await waitFor(() => expect(chargeButton().disabled).toBe(false));
  expect(cart.clearCart).not.toHaveBeenCalled();
  expect(cart.newOrder).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
  expect(printReceipt).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
});

it('keeps the acknowledged order when a close starts during creation', async () => {
  createOrder.mockImplementationOnce(async () => {
    reserveClose();
    return { orderId: '500' };
  });
  await submitCard();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  expect(cart.serverOrderId).toBe(500);
  expect(processPayment).not.toHaveBeenCalled();
  expect(enqueue).not.toHaveBeenCalled();
});

it.each(['create', 'charge'])('keeps a replacement cart from another tab during %s', async phase => {
  const key = 'pos-active-cart:101:1';
  const replacement = JSON.stringify({ state: { localOrderId: 'another-tab', items: [] } });
  if (phase === 'create') createOrder.mockImplementationOnce(async () => {
    localStorage.setItem(key, replacement);
    return { orderId: '500' };
  });
  else processPayment.mockImplementationOnce(async () => {
    localStorage.setItem(key, replacement);
    return { message: 'ok' };
  });
  await submitCard();
  if (phase === 'create') await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  else {
    // The server took the money: an error would ask for it a second time.
    await waitFor(() => expect(toastMock.success).toHaveBeenCalledOnce());
    expect(toastMock.success.mock.calls[0][0]).toBe('Order #500 is paid.');
    expect(toastMock.error).not.toHaveBeenCalled();
  }
  expect(cart.setServerOrderId).toHaveBeenCalledTimes(phase === 'create' ? 0 : 1);
  expect(processPayment).toHaveBeenCalledTimes(phase === 'create' ? 0 : 1);
  expect(cart.newOrder).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
  expect(localStorage.getItem(key)).toBe(replacement);
});

it.each(['missing', 'wrong location', 'different id', 'different items'])('refuses a %s persisted cart before creation', async kind => {
  if (kind === 'missing') localStorage.removeItem('pos-active-cart:101:1');
  if (kind === 'wrong location') setActiveLocationScope(2);
  if (kind === 'different id') saveTestCart({ ...cart, localOrderId: 'cart-2' });
  if (kind === 'different items') saveTestCart({ ...cart, items: [] });
  await submitCard();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  expect(createOrder).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
});

async function confirmGift(balance = 50, beforeCharge?: () => void) {
  setActiveLocationScope(1);
  if (!cart.serverOrderId) saveTestCart(cart);
  getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', isActive: true, currentBalance: balance } });
  render(<Payment />);
  selectMethod('Gift Card');
  fireEvent.change(screen.getByLabelText('Gift card code'), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  await waitFor(() => expect(chargeButton().disabled).toBe(false));
  beforeCharge?.();
  fireEvent.click(chargeButton());
}

it.each([
  { compat: false, lost: true },
  { compat: false, lost: false },
  { compat: true, lost: true },
  { compat: true, lost: false },
])('stops before settlement if creation is uncertain (combo $compat, lost reply $lost)', async ({ compat, lost }) => {
  combo.enabled = compat;
  const create = compat ? combo.create : createOrder;
  if (lost) create.mockRejectedValueOnce(new TypeError('lost reply'));
  else create.mockResolvedValueOnce({ orderId: '1.2' });
  await confirmGift();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  expect(create).toHaveBeenCalledTimes(1);
  expect(create).toHaveBeenCalledWith(expect.objectContaining({ paymentMethod: 'split' }), expect.objectContaining({ headers: { 'X-Business-Id': '101' } }));
  expect(settleGiftPayment).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
  expect(enqueue).not.toHaveBeenCalled();
  expect(recordCashSale).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
});

it('requires a persisted server order and replays a lost gift response after checkout reopens', async () => {
  setActiveLocationScope(1);
  cart.setServerOrderId.mockImplementationOnce((serverOrderId: number) => {
    cart.serverOrderId = serverOrderId;
    saveTestCart(cart);
  });
  settleGiftPayment.mockRejectedValueOnce(new TypeError('lost reply'))
    .mockResolvedValueOnce({ orderId: '500' });
  await confirmGift();
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(1));
  cleanup();
  await confirmGift(0);
  await waitFor(() => expect(addReceipt).toHaveBeenCalledTimes(1));
  expect(addReceipt.mock.calls[0][0]).toMatchObject({ id: '500' });
  expect(createOrder).toHaveBeenCalledTimes(1);
  expect(settleGiftPayment.mock.calls[0]).toEqual(settleGiftPayment.mock.calls[1]);
  expect(processPayment).not.toHaveBeenCalled();
  expect(recordCashSale).not.toHaveBeenCalled();
});

it('stops before debit if the order id is missing from the saved cart', async () => {
  setActiveLocationScope(1);
  cart.setServerOrderId.mockImplementationOnce((id: number) => { cart.serverOrderId = id; });
  await confirmGift();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  expect(settleGiftPayment).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
});

it('discards verification when the account changes during gift lookup', async () => {
  getGiftCardByCode.mockImplementationOnce(async () => {
    setTestBusinessToken(101, 2);
    return { giftCard: { code: 'GC-1', isActive: true, currentBalance: 50 } };
  });
  render(<Payment />);
  selectMethod('Gift Card');
  fireEvent.change(screen.getByLabelText('Gift card code'), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText('Gift card not found or could not be verified.');
  expect(chargeButton().disabled).toBe(true);
  expect(createOrder).not.toHaveBeenCalled();
});

it.each([true, false])('stops after an account switch during session lookup (combo %s)', async (compat) => {
  combo.enabled = compat;
  await confirmGift(50, () => {
    getCurrentSession.mockClear().mockImplementationOnce(async () => {
      setTestBusinessToken(101, 2);
      return { hasOpenSession: true, session: { id: '10', locationId: '1' } };
    });
  });
  await waitFor(() => expect(getCurrentSession).toHaveBeenCalledTimes(1));
  await waitFor(() => expect(chargeButton().disabled).toBe(false));
  expect(combo.create).not.toHaveBeenCalled();
  expect(createOrder).not.toHaveBeenCalled();
  expect(settleGiftPayment).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
});

it('discards a delayed gift lookup after editing the code and uses only the newly verified card', async () => {
  let finish: (() => void) | undefined;
  const pending = new Promise<void>((resolve) => {
    finish = resolve;
  });
  const active = (code: string) => ({ giftCard: { code, isActive: true, currentBalance: 50 } });
  getGiftCardByCode.mockImplementationOnce(async () => {
    await pending;
    return active('GC-A');
  }).mockResolvedValueOnce(active('GC-B'));

  render(<Payment />);
  selectMethod('Gift Card');
  const input = screen.getByLabelText('Gift card code');

  fireEvent.change(input, { target: { value: 'gc-a' } });
  fireEvent.click(screen.getByText('Verify'));
  fireEvent.change(input, { target: { value: ' gc-b ' } });
  await act(async () => {
    finish?.();
    await pending;
  });

  expect(chargeButton().disabled).toBe(true);
  fireEvent.click(chargeButton());
  expect(createOrder).not.toHaveBeenCalled();
  expect(settleGiftPayment).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText(/Verified GC-B/);
  expect(chargeButton().disabled).toBe(false);
});

it('rejects a persisted gift order with a stale item note before charging', async () => {
  setActiveLocationScope(1);
  cart.serverOrderId = 500;
  posLocationStorage?.setItem('pos-active-cart', {
    state: { localOrderId: cart.localOrderId, serverOrderId: 500, items: [{ ...burger, notes: 'No onions' }] },
  });
  settleGiftPayment.mockResolvedValue({ orderId: '500' });
  await confirmGift();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  expect(settleGiftPayment).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
});

function replaceCart(change: string) {
  const replacement = {
    localOrderId: change === 'identity' ? 'cart-2' : cart.localOrderId,
    items: change === 'lines' ? [{ ...burger, notes: 'Cheese' }] : cart.items,
    serverOrderId: change === 'server' ? 701 : cart.serverOrderId,
  };
  if (change === 'stored') {
    posLocationStorage?.setItem('pos-active-cart', { state: { ...replacement, localOrderId: 'cart-2' } });
  } else if (change === 'memory') {
    cart.localOrderId = 'cart-2';
  } else {
    Object.assign(cart, replacement);
    saveTestCart(cart);
  }
}

it.each(['identity', 'memory', 'stored', 'lines', 'server'])(
  'does not attach a newly created order to a replacement cart (%s)',
  async (change) => {
    createOrder.mockImplementationOnce(async () => {
      replaceCart(change);
      return { orderId: '500' };
    });
    await confirmGift();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(cart.setServerOrderId).not.toHaveBeenCalled();
    expect(settleGiftPayment).not.toHaveBeenCalled();
    expect(cart.newOrder).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
  },
);

it.each(['identity', 'memory', 'stored', 'lines', 'server'])(
  'acknowledges the paid gift order without resetting a replacement cart (%s)',
  async (change) => {
    setActiveLocationScope(1);
    cart.serverOrderId = 500;
    saveTestCart(cart);
    settleGiftPayment.mockImplementationOnce(async () => {
      replaceCart(change);
      return { orderId: '500' };
    });
    await confirmGift();
    await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(toastMock.success).toHaveBeenCalledWith('Payment complete'));
    expect(localStorage.getItem('pos-gift-payment:101:500')).toBeNull();
    expect(cart.newOrder).not.toHaveBeenCalled();
    expect(printReceipt).not.toHaveBeenCalled();
    expect(addReceipt).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
    if (change === 'stored') {
      fireEvent.click(chargeButton());
      expect(chargeButton().disabled).toBe(true);
      expect(settleGiftPayment).toHaveBeenCalledTimes(1);
    }
  },
);

it('leaves the next cart in place if a later receipt printer response arrives', async () => {
  setActiveLocationScope(1);
  cart.serverOrderId = 500;
  saveTestCart(cart);
  settleGiftPayment.mockResolvedValueOnce({ orderId: '500' });
  cart.newOrder.mockImplementationOnce(() => {
    cart.localOrderId = 'cart-2';
    cart.items = [];
    cart.serverOrderId = null;
    saveTestCart(cart);
  });
  printReceipt.mockImplementationOnce(async () => {
    activeCart.current = { ...cart, items: [{ ...burger, notes: 'New sale' }] };
    saveTestCart(activeCart.current);
    return { kind: 'ok' };
  });
  await confirmGift();
  await waitFor(() => expect(printReceipt).toHaveBeenCalledTimes(1));
  expect(cart.newOrder).toHaveBeenCalledTimes(1);
  expect(activeCart.current.items).toEqual([{ ...burger, notes: 'New sale' }]);
  // The receipt opened with the payment, the printer moves nobody afterwards.
  expect(navigate.mock.calls).toEqual([['/receipt']]);
});

it('resets the matching gift cart and opens its receipt when no other cart intervenes', async () => {
  cart.setServerOrderId.mockImplementationOnce((serverOrderId: number) => {
    cart.serverOrderId = serverOrderId;
    saveTestCart(cart);
  });
  settleGiftPayment.mockResolvedValueOnce({ orderId: '500' });
  cart.newOrder.mockImplementationOnce(() => {
    cart.localOrderId = 'cart-2';
    cart.items = [];
    cart.serverOrderId = null;
    saveTestCart(cart);
  });
  await confirmGift();
  await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipt'));
  expect(cart.setServerOrderId).toHaveBeenCalledWith(500);
  expect(cart.newOrder).toHaveBeenCalledTimes(1);
  expect(addReceipt).toHaveBeenCalledTimes(1);
});

it.each(['recover', 'wrong session', 'successor', 'sessionless', 'wrong location', 'wrong tenant', 'wrong order', 'lost proof', 'altered cart'] as const)(
  'limits a gift replay to the specific prior drawer (%s)',
  async kind => {
    settleGiftPayment.mockRejectedValueOnce(new TypeError('lost reply')).mockResolvedValueOnce({ orderId: '500' });
    await confirmGift();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(settleGiftPayment).toHaveBeenCalledOnce();
    const [request, options] = settleGiftPayment.mock.calls[0];
    cleanup();
    openTradeDrawer(11);
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '11', locationId: '1' } });
    getOrderDetail.mockImplementationOnce(async () => {
      if (kind === 'lost proof') localStorage.removeItem('pos-gift-payment:101:500');
      return {
        order: {
          id: kind === 'wrong order' ? '501' : '500',
          ownerId: kind === 'wrong tenant' ? '102' : '101',
          sessionId: kind === 'wrong session' ? '9' : kind === 'successor' ? '11' : kind === 'sessionless' ? '0' : '10',
          locationId: kind === 'wrong location' ? '2' : '1',
        },
      };
    });
    if (kind === 'altered cart') {
      cart.items = [{ ...burger, notes: 'Omit pickles' }];
      saveTestCart(cart);
    }
    toastMock.error.mockClear();
    await confirmGift(0);
    await waitFor(() => expect(kind === 'recover' ? toastMock.success : toastMock.error).toHaveBeenCalled());
    if (kind === 'recover') {
      expect(settleGiftPayment).toHaveBeenLastCalledWith({ ...request, replayOnly: true }, options);
      expect(localStorage.getItem('pos-gift-payment:101:500')).toBeNull();
      expect(chargeButton().disabled).toBe(true);
    } else {
      expect(settleGiftPayment).toHaveBeenCalledOnce();
    }
    expect(localStorage.getItem('pos-drawer-movement:101:11')).toBeNull();
    expect(createOrder).toHaveBeenCalledOnce();
    expect(cart.setServerOrderId).toHaveBeenCalledOnce();
    expect(persist).not.toHaveBeenCalled();
    expect(addReceipt).not.toHaveBeenCalled();
    expect(recordCashSale).not.toHaveBeenCalled();
    expect(cart.newOrder).not.toHaveBeenCalled();
    expect(printReceipt).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
  }
);

it('says that a recovered gift payment is through when the cashier has left meanwhile', async () => {
  let answer!: () => void;
  settleGiftPayment
    .mockRejectedValueOnce(new TypeError('lost reply'))
    .mockImplementationOnce(() => new Promise(done => { answer = () => done({ orderId: '500' }); }));
  await confirmGift();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  cleanup();
  openTradeDrawer(11);
  getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '11', locationId: '1' } });
  getOrderDetail.mockResolvedValueOnce({ order: { id: '500', ownerId: '101', sessionId: '10', locationId: '1' } });
  toastMock.error.mockClear();
  await confirmGift(0);
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(2));
  cleanup();
  answer();
  await waitFor(() => expect(toastMock.success).toHaveBeenCalledOnce());
  expect(toastMock.success.mock.calls[0][0]).toBe('Order #500 is paid.');
  expect(toastMock.error).not.toHaveBeenCalled();
});

it('prevents a new gift attempt for another drawer even when the ticket is fully gift funded', async () => {
  cart.serverOrderId = 500;
  saveTestCart(cart);
  getOrderDetail.mockResolvedValueOnce({ order: { id: '500', ownerId: '101', locationId: '1', sessionId: '9' } });
  await confirmGift();
  await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
  expect(settleGiftPayment).not.toHaveBeenCalled();
  expect(persist).not.toHaveBeenCalled();
  expect(localStorage.getItem('pos-gift-payment:101:500')).toBeNull();
});

it.each(['close', 'edit', 'denied marker'])('rechecks the drawer after computing gift proof (%s)', async change => {
  const digest = crypto.subtle.digest.bind(crypto.subtle);
  const hash = vi.spyOn(crypto.subtle, 'digest').mockImplementationOnce(async (...args) => {
    const result = await digest(...args);
    if (change === 'close') reserveClose();
    if (change === 'edit') {
      const updated = { ...cart, customerName: 'Updated' };
      saveTestCart(updated);
    }
    return result;
  });
  const setItem = localStorage.setItem.bind(localStorage);
  const write = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (change === 'denied marker' && key.startsWith('pos-drawer-movement:')) throw new Error('Quota exceeded');
    setItem(key, value);
  });
  try {
    await confirmGift();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(hash).toHaveBeenCalled();
    expect(settleGiftPayment).not.toHaveBeenCalled();
    expect(localStorage.getItem('pos-gift-payment:101:500')).toBeNull();
    expect(addReceipt).not.toHaveBeenCalled();
  } finally {
    hash.mockRestore();
    write.mockRestore();
  }
});

it('holds the close turn until the atomic gift payment finishes', async () => {
  let release!: () => void;
  settleGiftPayment.mockImplementationOnce(() => new Promise(resolve => {
    release = () => resolve({ orderId: '500' });
  }));
  await confirmGift();
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledOnce());
  vi.useFakeTimers();
  try {
    const closeSession = vi.fn(async () => ({ message: 'Closed', replayed: false }));
    const close = closeSessionWithFallback({
      payload: { sessionId: 10, closingFloat: 0 },
      resolveSessionId: async () => 10,
      closeSession,
    });
    await act(async () => { await vi.advanceTimersByTimeAsync(61_000); });
    const closes = closeSession.mock.calls.length;
    await act(async () => {
      release();
      await vi.advanceTimersByTimeAsync(10);
      await close;
    });
    expect(closes).toBe(0);
    expect(closeSession).toHaveBeenCalledOnce();
    expect(settleGiftPayment).toHaveBeenCalledOnce();
    expect(processPayment).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});
