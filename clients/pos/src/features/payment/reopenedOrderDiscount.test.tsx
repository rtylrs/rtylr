/**
 * A cashier reopens a saved order, gives a discount with F2 and takes the
 * payment. The screens are the real ones; the server is played here with the
 * rules of pos-orders: what a discount, a save and a payment store. It takes
 * the prices of the lines as they are sent, where the real one looks them up.
 */
import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useNavigate } from 'react-router-dom';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

interface Line { unitPrice: number; quantity: number; taxRate: number; modifierIds?: number[]; discountPct?: number }
interface Stored {
  discount: number;
  total: number;
  paid?: number;
  change?: number;
  drawer?: number;
}
const server = vi.hoisted(() => {
  /** What the server adds to a price for each extra it is told of. */
  const EXTRA = 0.75;
  /** Two decimals, an exact half to the even cent, as the server writes its totals. */
  const cents = (value: number) =>
    Number.isInteger(value * 8) && !Number.isInteger(value * 4)
      ? (2 * Math.round(value * 50)) / 100
      : Number(value.toFixed(2));
  const sums = (lines: Line[]) => {
    const price = (line: Line) => {
      const gross = (line.unitPrice + (line.modifierIds?.length ?? 0) * EXTRA) * line.quantity;
      return gross - gross * ((line.discountPct ?? 0) / 100);
    };
    const subtotal = lines.reduce((sum, line) => sum + price(line), 0);
    const tax = lines.reduce((sum, line) => sum + (price(line) * line.taxRate) / 100, 0);
    return { subtotal, tax };
  };
  const state = { status: 'pending', lines: [] as Line[], order: { discount: 0, total: 0 } as Stored };
  return {
    state,
    reset(unitPrice = 50) {
      this.open([{ unitPrice, quantity: 2, taxRate: 10 }]);
    },
    open(lines: Line[]) {
      const { subtotal, tax } = sums(lines);
      state.status = 'pending';
      state.lines = lines;
      state.order = { discount: 0, total: cents(subtotal + tax) };
    },
    detail() {
      const { subtotal, tax } = sums(state.lines);
      const { discount, total } = state.order;
      return {
        order: {
          id: '31', orderNumber: '31', sessionId: '10', locationId: '1', status: state.status, subtotal,
          taxAmount: total ? cents(total - subtotal + discount) : tax, discountAmount: discount, total,
          items: state.lines.map((line, i) => ({
            id: String(41 + i), menuItemId: String(5 + i), name: 'Cake', ...line, status: 'pending',
          })),
        },
      };
    },
    /** domain/adjustments.rs, Discount::apply */
    discount(percent: number) {
      const { subtotal, tax } = sums(state.lines);
      const discount = state.order.discount + (subtotal * percent) / 100;
      state.order = { discount: cents(discount), total: cents(subtotal + tax - discount) };
    },
    /** domain/resume.rs, Edit::totals */
    save(lines: Line[]) {
      state.lines = lines;
      const { subtotal, tax } = sums(lines);
      const off = Math.min(state.order.discount, subtotal);
      state.order = { ...state.order, total: cents(subtotal - off + tax * (1 - off / subtotal)) };
    },
    /** domain/settlement.rs, tender */
    pay(method: string, paid: number) {
      const { total } = state.order;
      if (method === 'on_account') {
        state.order = { ...state.order, paid: 0, change: 0, drawer: 0 };
        return;
      }
      if (paid < total) throw new Error('Amount paid is less than order total');
      state.order = {
        ...state.order,
        paid,
        change: cents(paid - total),
        drawer: method === 'cash' ? total : 0,
      };
    },
  };
});

const flag = vi.hoisted(() => ({ register: false }));
const toast = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn(), dismiss: vi.fn() }));
const getOrderDetail = vi.hoisted(() => vi.fn());
const getCurrentSession = vi.hoisted(() => vi.fn());
const createOrder = vi.hoisted(() => vi.fn());
const discountOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const put = vi.hoisted(() => vi.fn());
const post = vi.hoisted(() => vi.fn());
const print = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({
    discountOrder,
    processPayment,
    createOrder,
    getOrderDetail,
    getCurrentSession,
    listHeldOrders: async () => ({
      orders: [{
        ...server.detail().order, createdAt: '2026-10-01T10:00:00Z', customerId: '8', customerName: 'Rana',
      }],
    }),
    openOrderTicket: async () => ({}),
  }),
  createRestRouteClient: () => ({ put, post }),
}));
vi.mock('sonner', () => ({ toast }));
vi.mock('@voxire/config', async original => ({
  ...(await original<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.register,
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../shared/components/OfflineBadge', () => ({ default: () => null }));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
vi.mock('../loyalty/loyaltyWorkflow', () => ({ earnPointsAfterPayment: async () => null }));
vi.mock('./paymentHardware', async original => ({
  ...(await original<typeof import('./paymentHardware')>()),
  printReceiptAndOpenDrawer: print,
  openDrawer: async () => ({ kind: 'ok' }),
}));

import { useKeyboardShortcuts } from '../../shared/hooks/useKeyboardShortcuts';
import { useCartStore } from '../../shared/stores/cartStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import Discount from '../discount';
import HeldOrders from '../orders/HeldOrders';
import OrderPanel from '../pos/components/OrderPanel';
import Payment from './index';
import MultiPayment from './MultiPayment';
import SplitBill from './SplitBill';

const Shortcuts: React.FC = () => {
  useKeyboardShortcuts();
  const navigate = useNavigate();
  return <button onClick={() => navigate(-1)}>leave</button>;
};

const queries = new QueryClient({ defaultOptions: { queries: { retry: false } } });
const recordCashSale = vi.fn();
const recordSplitCash = vi.fn();

beforeEach(() => {
  vi.clearAllMocks();
  resetTradeDrawer();
  openTradeDrawer();
  server.reset();
  flag.register = false;
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  getOrderDetail.mockReset().mockImplementation(async () => server.detail());
  createOrder.mockImplementation(async (request: { items: Line[] }) => {
    server.save(request.items);
    return { orderId: '31', orderNumber: '31' };
  });
  post.mockImplementation(async (_path: string, payload: { items: Line[] }) => {
    server.save(payload.items);
    return { isOk: () => true, value: { orderId: '31', orderNumber: '31' } };
  });
  useEmployeeSessionStore.setState(({ employee }) => ({
    employee: employee && {
      ...employee,
      capabilities: { ...employee.capabilities, canApplyDiscount: true, maxDiscountPct: 100 },
    },
  }));
  useCashDrawerStore.setState({ recordCashSale, recordSplitCash });
  useOfflineQueueStore.setState({ queue: [] });
  useReceiptsStore.setState({ receipts: [] });
  discountOrder.mockImplementation(async (request: { discountValue: number }) => {
    server.discount(request.discountValue);
    return {};
  });
  put.mockImplementation(async (_path: string, payload: { items: Line[] }) => {
    server.save(payload.items);
    return { isOk: () => true, value: { success: true } };
  });
  processPayment.mockImplementation(async (request: { paymentMethod: string; amountPaid: number }) => {
    server.pay(request.paymentMethod, request.amountPaid);
    return {};
  });
  print.mockResolvedValue({ kind: 'ok' });
});
afterEach(() => {
  cleanup();
  queries.clear();
  useCartStore.getState().clearCart();
  resetTradeDrawer();
});

function open(path: string) {
  render(
    <QueryClientProvider client={queries}>
      <MemoryRouter initialEntries={[path]}>
        <Shortcuts />
        <Routes>
          <Route path="/held" element={<HeldOrders />} />
          <Route path="/" element={<OrderPanel />} />
          <Route path="/orders" element={<p>Orders page</p>} />
          <Route path="/discount/:orderId" element={<Discount />} />
          <Route path="/payment" element={<Payment />} />
          <Route path="/payment/:orderId" element={<MultiPayment />} />
          <Route path="/split-bill/:orderId" element={<SplitBill />} />
          <Route path="/receipt" element={<p>Receipt page</p>} />
          <Route path="/receipts" element={<p>Receipts page</p>} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}
const orderPage = () => screen.findByRole('button', { name: /Complete Order/ });
const press = (key: string) => fireEvent.keyDown(window, { key });

async function reopen() {
  open('/held');
  fireEvent.click(await screen.findByRole('button', { name: 'Resume' }));
  await orderPage();
}

/** Presses F2 and fills in the discount; the button shows once the order is read. */
async function typeDiscount(percent: number) {
  press('F2');
  fireEvent.change(await screen.findByLabelText('Discount %'), { target: { value: String(percent) } });
  return screen.getByRole('button', { name: `Apply ${percent}%` });
}
async function discount(percent = 10) {
  const apply = await typeDiscount(percent);
  await waitFor(() => expect(apply).toHaveProperty('disabled', false));
  fireEvent.click(apply);
  await waitFor(() => expect(screen.queryByLabelText('Discount %')).toBeNull());
}

const TOTAL_CHANGED = 'The total of this order has changed. Check the new total, then confirm again.';
const CONFIRM = /^(Confirm Payment ·|Put .* on account)/;
/** Complete Order, then the order's payment as the Orders page opens it. */
async function payFromOrders() {
  fireEvent.click(await orderPage());
  await screen.findByText('Orders page');
  cleanup();
  open('/payment/31');
  expect(await screen.findAllByText('$99.00')).not.toHaveLength(0);
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await screen.findByText(/Receipts? page/);
}

const confirmButton = () => screen.getByRole('button', { name: CONFIRM });
/** Opens Payment and fills in the tender. */
async function tender(method: string) {
  press('Enter');
  await screen.findByRole('button', { name: CONFIRM });
  if (method === 'cash') {
    fireEvent.click(screen.getByText('Cash'));
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '20000000' } });
  } else if (method === 'on_account') {
    fireEvent.click(screen.getByText('On account'));
  } else {
    attest();
  }
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
}
const attest = () => fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));

/** What the customer was asked for and everything that was booked for it. */
function booked(asked: string | null) {
  return {
    asked,
    sent: processPayment.mock.calls.map(([request]) => request.amountPaid),
    stored: server.state.order,
    tillDrawer: recordCashSale.mock.calls.map(([amount]) => amount),
    printed: print.mock.calls.map(([receipt]) => [receipt.total, receipt.discountAmount]),
  };
}

it.each(['cash', 'card', 'on_account'])('charges a reopened order less its discount by %s', async method => {
  await reopen();
  await discount();
  expect(screen.getByRole('button', { name: /Charge/ }).textContent).toContain('$99.00');
  flag.register = method === 'on_account';
  await tender(method);
  const asked = confirmButton().textContent;
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');

  expect(booked(asked)).toEqual({
    asked: method === 'on_account' ? 'Put $99.00 on account' : 'Confirm Payment · $99.00',
    sent: [99],
    stored: {
      discount: 10, total: 99, paid: method === 'on_account' ? 0 : 99, change: 0, drawer: method === 'cash' ? 99 : 0,
    },
    tillDrawer: method === 'cash' ? [99] : [],
    printed: [[99, 10]],
  });
});

it('charges lira less their discount', async () => {
  server.reset(4_500_000);
  await reopen();
  await discount();
  await tender('cash');
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(processPayment.mock.calls[0][0].amountPaid).toBe(8_910_000);
  expect(server.state.order).toMatchObject({ total: 8_910_000, change: 0, drawer: 8_910_000 });
});

const NOT_PAID =
  'Do not take the money twice. The order is saved, but its payment is not recorded. Try again or ask a manager, and do not enter the order again.';
const refusal = (statusCode: number, message: string) =>
  Object.assign(new Error(`unexpected status ${statusCode}`), { statusCode, body: JSON.stringify({ message }) });

/** A new order is saved, and then its payment is refused. */
async function failedCharge() {
  open('/');
  await orderPage();
  processPayment.mockRejectedValueOnce(refusal(400, 'some reason'));
  await tender('cash');
  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(NOT_PAID, expect.anything()));
  expect(useCartStore.getState().serverOrderId).toBe(31);
}
const back = () => fireEvent.click(screen.getByRole('button', { name: /Back to POS/ }));

function newCart() {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 5, name: 'Cake', unitPrice: 50, quantity: 2, taxRate: 10 });
}

it.each(['on the payment screen', 'after going back to the cart'])(
  'takes a discount given after the payment failed, %s',
  async place => {
    newCart();
    await failedCharge();
    if (place !== 'on the payment screen') back();
    await discount();
    await tender('cash');
    const asked = confirmButton().textContent;
    fireEvent.click(confirmButton());
    await screen.findByText('Receipt page');
    expect(booked(asked)).toEqual({
      asked: 'Confirm Payment · $99.00',
      sent: [110, 99],
      stored: { discount: 10, total: 99, paid: 99, change: 0, drawer: 99 },
      tillDrawer: [99],
      printed: [[99, 10]],
    });
  },
);

it.each([
  ['The register session is not open for this cashier',
    'The register for this order is closed or at another location. Check that yours is open here.'],
  ['Amount paid is less than order total', undefined],
])('keeps one order when its payment is refused twice: %s', async (message, description) => {
  newCart();
  open('/');
  await orderPage();
  processPayment.mockRejectedValue(refusal(400, message));
  await tender('cash');
  for (const times of [1, 2]) {
    await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
    fireEvent.click(confirmButton());
    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(times));
    expect(toast.error).toHaveBeenLastCalledWith(NOT_PAID, expect.objectContaining({ description, position: 'top-center' }));
  }
  expect(createOrder.mock.calls.length + post.mock.calls.length).toBe(1);
  expect(processPayment.mock.calls.map(([request]) => request.orderId)).toEqual(['31', '31']);
  expect(server.state.order.paid).toBeUndefined();
  expect(recordCashSale).not.toHaveBeenCalled();
  expect(useOfflineQueueStore.getState().queue).toEqual([]);
});

it('says the same of an order paid from Orders, and is not sure once the payment was sent', async () => {
  open('/payment/31');
  expect(await screen.findAllByText('$110.00')).not.toHaveLength(0);
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  const finalize = async (times: number) => {
    await waitFor(() => expect(screen.getByRole('button', { name: /Finalize/ })).toHaveProperty('disabled', false));
    fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(times));
  };
  const notSure = 'We could not confirm the payment. Check the order before taking money again.';
  processPayment.mockRejectedValueOnce(refusal(400, 'some reason'));
  await finalize(1);
  expect(toast.error).toHaveBeenLastCalledWith(NOT_PAID, expect.anything());
  processPayment.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  await finalize(2);
  expect(toast.error).toHaveBeenLastCalledWith(notSure, expect.anything());
  // The server takes the money, and the drawer is another one when the answer comes.
  processPayment.mockImplementationOnce(async () => {
    useCashDrawerStore.setState({ opened: false });
    return {};
  });
  await finalize(3);
  expect(toast.error).toHaveBeenLastCalledWith(notSure, expect.anything());
  expect(recordSplitCash).not.toHaveBeenCalled();
});

it.each([
  ['a combo', { comboId: 8 }, 0],
  ['an extra', { modifiers: [{ id: 9, name: 'Oat milk', priceDelta: 0.75 }] }, 0],
  ['an amount off a line', {}, 1],
])('says why an order with %s was not saved, not that it needs a connection', async (_kind, extra, amountOff) => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 5, name: 'Latte', unitPrice: 4, taxRate: 0, ...extra });
  if (amountOff) useCartStore.getState().setItemDiscount(useCartStore.getState().items[0].lineId, 0, amountOff);
  open('/');
  await orderPage();
  await tender('cash');
  post.mockResolvedValueOnce({
    isOk: () => false, isErr: () => true, error: { status: 400, code: 'BAD_REQUEST', message: 'Discount exceeds your allowed limit' },
  });
  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledOnce());
  expect(toast.error).toHaveBeenCalledWith('The sale was not saved. No payment was recorded.', expect.objectContaining({
    description: 'This discount is above your allowed limit. Ask a manager.',
  }));
  expect(post).toHaveBeenCalledOnce();
  expect(processPayment).not.toHaveBeenCalled();
  expect(useOfflineQueueStore.getState().queue).toEqual([]);
  expect(useCartStore.getState().items).toHaveLength(1);
});

it.each([
  ['a 500', { status: 500, code: 'INTERNAL', message: 'Internal server error' }],
  ['no answer', { status: 0, code: 'NETWORK', message: 'Failed to fetch' }],
])('is not sure of an order with an extra after %s, and does not queue it', async (_kind, error) => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({
    productId: 5, name: 'Latte', unitPrice: 4, taxRate: 0, modifiers: [{ id: 9, name: 'Oat milk', priceDelta: 0.75 }],
  });
  open('/');
  await orderPage();
  await tender('cash');
  post.mockResolvedValueOnce({ isOk: () => false, isErr: () => true, error });
  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledOnce());
  expect(toast.error).toHaveBeenCalledWith(
    'We could not confirm that the sale was saved. No payment was recorded. Look under Orders before you ring it up again.',
    expect.objectContaining({ description: undefined }),
  );
  expect(useOfflineQueueStore.getState().queue).toEqual([]);
  expect(recordCashSale).not.toHaveBeenCalled();
});

it.each([
  ['a new order', 'has no answer'],
  ['a saved order', 'has no answer'],
  ['a new order', 'finds another register'],
  ['a saved order', 'finds another register'],
])('names a register check before %s is paid in cash that %s', async (kind, answer) => {
  if (kind === 'a new order') newCart();
  if (kind === 'a new order') open('/');
  else await reopen();
  await orderPage();
  await tender('cash');
  if (answer === 'has no answer') getCurrentSession.mockRejectedValue(refusal(503, 'unavailable'));
  else getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '99', locationId: '1' } });
  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledOnce());
  expect(toast.error).toHaveBeenCalledWith(
    'Could not check your register. No payment was recorded. Check your connection, then try again.',
    expect.objectContaining({ position: 'top-center' }),
  );
  expect(createOrder).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
});

it.each([
  ['the register check fails', () => useCashDrawerStore.setState({ opened: false })],
  ['another person signs in', () => openTradeDrawer(10, '9')],
])('finishes a sale that is stored on the till when %s at that moment', async (_what, happens) => {
  newCart();
  open('/');
  await orderPage();
  await tender('cash');
  createOrder.mockRejectedValue(new TypeError('Failed to fetch'));
  const stop = useOfflineQueueStore.subscribe(({ queue }) => {
    if (queue.length) happens();
  });
  fireEvent.click(confirmButton());
  await waitFor(() => expect(useCartStore.getState().items).toEqual([]));
  stop();
  expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
  expect(recordCashSale.mock.calls.map(([amount]) => amount)).toEqual([110]);
  expect(useReceiptsStore.getState().receipts).toMatchObject([{ total: 110 }]);
  expect(toast.error).not.toHaveBeenCalled();
  // Whatever is on the screen now, there is nothing left to sell.
  await waitFor(() => expect(screen.queryByRole('button', { name: CONFIRM })?.hasAttribute('disabled') ?? true).toBe(true));
  expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
});

it('keeps the cart and counts no cash when the storage of the till is full', async () => {
  newCart();
  open('/');
  await orderPage();
  await tender('cash');
  createOrder.mockRejectedValue(new TypeError('Failed to fetch'));
  const full = vi.spyOn(localStorage, 'setItem').mockImplementation(() => {
    throw new DOMException('Full', 'QuotaExceededError');
  });
  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledOnce());
  full.mockRestore();
  expect(useOfflineQueueStore.getState().queue).toEqual([]);
  expect(useCartStore.getState().items).toHaveLength(1);
  expect(recordCashSale).not.toHaveBeenCalled();
  expect(useReceiptsStore.getState().receipts).toEqual([]);
});

it('pays such an order from Orders after Complete Order', async () => {
  newCart();
  await failedCharge();
  back();
  await discount();
  await payFromOrders();
  expect(server.state.order).toEqual({ discount: 10, total: 99, paid: 99, change: 0, drawer: 99 });
  expect(recordSplitCash).toHaveBeenCalledWith(99, '31');
});

it('keeps the price of an extra and of a combo when the order is saved again', async () => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({
    productId: 5, name: 'Latte', unitPrice: 4, quantity: 2, taxRate: 10, modifiers: [{ id: 9, name: 'Oat milk', priceDelta: 0.75 }],
  });
  useCartStore.getState().addItem({ productId: 1, comboId: 8, name: 'Breakfast', unitPrice: 12 });
  await failedCharge();
  expect(server.state.order.total).toBe(22.45);
  back();
  await discount();
  await tender('cash');
  toast.error.mockClear();
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(toast.error).not.toHaveBeenCalled();
  expect(put).toHaveBeenLastCalledWith(expect.anything(), expect.objectContaining({
    items: [expect.objectContaining({ menuItemId: 5, modifierIds: [9] }), expect.objectContaining({ comboId: 8 })],
  }), expect.anything());
  // 21.50 less 10%, and the tax of 0.95 less 10%: 20.205.
  expect(processPayment).toHaveBeenLastCalledWith(expect.objectContaining({ amountPaid: 20.21 }), expect.anything());
  expect(server.state.order).toMatchObject({ total: 20.21, paid: 20.21, change: 0 });
});

it('takes the exact cash of a total with a third decimal', async () => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 5, name: 'Gum', unitPrice: 1.04, quantity: 1, taxRate: 10 });
  // 1.04 and its tax of 0.104.
  expect(useCartStore.getState().subtotal() + useCartStore.getState().taxTotal()).toBeGreaterThan(1.14);
  open('/');
  await orderPage();
  await tender('cash');
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '1.14' } });
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(booked(null)).toMatchObject({ sent: [1.14], stored: { paid: 1.14, change: 0 }, tillDrawer: [1.14] });
});

it('opens Multi payment for an order the kitchen started on, without saving it', async () => {
  await reopen();
  server.state.status = 'preparing';
  put.mockClear();
  server.state.order.discount = 10;
  server.state.order.total = 99;
  await tender('cash');
  fireEvent.click(screen.getByRole('button', { name: 'Multi-pay' }));
  await waitFor(() => expect(confirmButton().textContent).toContain('$99.00'));
  expect(toast.error).toHaveBeenCalledWith(TOTAL_CHANGED);
  fireEvent.click(screen.getByRole('button', { name: 'Multi-pay' }));
  await screen.findByRole('button', { name: 'Add Payment' });
  expect(put).not.toHaveBeenCalled();
});

it.each([
  ['another till gives a discount', 0, 10, '$110.00', '$99.00', 99],
  ['its discount is taken back', 10, 0, '$99.00', '$110.00', 110],
])('asks again when %s before the charge', async (_change, first, later, before, after, total) => {
  await reopen();
  if (first) await discount(first);
  await tender('cash');
  expect(confirmButton().textContent).toContain(before);
  server.state.order.discount = later;

  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(TOTAL_CHANGED));
  expect(processPayment).not.toHaveBeenCalled();
  expect(recordCashSale).not.toHaveBeenCalled();
  expect(print).not.toHaveBeenCalled();

  await waitFor(() => expect(confirmButton().textContent).toContain(after));
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(booked(null)).toEqual({
    asked: null,
    sent: [total],
    stored: { discount: later, total, paid: total, change: 0, drawer: total },
    tillDrawer: [total],
    printed: [[total, later]],
  });
});

it('asks for a new tick when the total changed under a card payment', async () => {
  await reopen();
  await tender('card');
  server.state.order.discount = 10;
  fireEvent.click(confirmButton());
  await waitFor(() => expect(confirmButton().textContent).toContain('$99.00'));
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', true));
  attest();
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(server.state.order).toMatchObject({ total: 99, paid: 99, change: 0 });
});

it("shows the server's own total when a price changed there", async () => {
  await reopen();
  await tender('cash');
  put.mockImplementationOnce(async () => {
    server.reset(60);
    return { isOk: () => true, value: { success: true } };
  });
  fireEvent.click(confirmButton());
  await waitFor(() => expect(confirmButton().textContent).toContain('$132.00'));
  expect(processPayment).not.toHaveBeenCalled();
});

it('asks again when the server lowers the discount of an order that lost an item', async () => {
  await reopen();
  await discount(10);
  const { items, updateQuantity } = useCartStore.getState();
  act(() => updateQuantity(items[0].lineId, 1));
  await tender('cash');
  expect(confirmButton().textContent).toContain('$44.00');
  // 10% of the item that is left.
  put.mockImplementation(async (_path: string, payload: { items: Line[] }) => {
    server.state.order.discount = 5;
    server.save(payload.items);
    return { isOk: () => true, value: { success: true } };
  });

  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(TOTAL_CHANGED));
  expect(processPayment).not.toHaveBeenCalled();
  expect(recordCashSale).not.toHaveBeenCalled();
  await waitFor(() => expect(confirmButton().textContent).toContain('$49.50'));
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(booked(null)).toMatchObject({ sent: [49.5], tillDrawer: [49.5], printed: [[49.5, 5]] });
});

it('charges an unchanged order at the first press', async () => {
  await reopen();
  await tender('cash');
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(toast.error).not.toHaveBeenCalled();
  expect(processPayment.mock.calls[0][0].amountPaid).toBe(110);
});

it('says when the discount is saved but the new total is not read, and Payment reads it', async () => {
  await reopen();
  const apply = await typeDiscount(10);
  await waitFor(() => expect(apply).toHaveProperty('disabled', false));
  getOrderDetail.mockRejectedValueOnce(new Error('Failed to fetch'));
  fireEvent.click(apply);
  await orderPage();
  expect(toast.warning).toHaveBeenCalledWith(
    'The discount is saved, but the new total could not be read. Payment reads it again before it charges.',
  );
  await tender('cash');
  fireEvent.click(confirmButton());
  await waitFor(() => expect(confirmButton().textContent).toContain('$99.00'));
  expect(processPayment).not.toHaveBeenCalled();
});

it('gives no second discount before the first one and the total are on the screen', async () => {
  await reopen();
  await discount();
  getOrderDetail.mockRejectedValueOnce(new Error('Failed to fetch'));
  const apply = await typeDiscount(5);
  await screen.findByText('The order could not be read. Read it again before you give a discount.');
  expect(apply).toHaveProperty('disabled', true);

  fireEvent.click(screen.getByRole('button', { name: 'Read again' }));
  await waitFor(() => expect(apply).toHaveProperty('disabled', false));
  expect(screen.getByText('Discount so far').parentElement?.textContent).toContain('$10.00');
  expect(screen.getByText('Total now').parentElement?.textContent).toContain('$99.00');
  expect(discountOrder).toHaveBeenCalledOnce();
});

it('takes neither a payment nor another discount while one is on its way', async () => {
  await reopen();
  const apply = await typeDiscount(10);
  await waitFor(() => expect(apply).toHaveProperty('disabled', false));
  let answer = () => {};
  discountOrder.mockImplementationOnce(() => new Promise(done => {
    answer = () => { server.discount(10); done({}); };
  }));
  fireEvent.click(apply);
  await waitFor(() => expect(screen.getByRole('button', { name: /Applying/ })).toHaveProperty('disabled', true));
  press('Enter');
  press('F2');
  fireEvent.click(screen.getByRole('button', { name: /Applying/ }));
  expect(screen.queryByRole('button', { name: /Confirm Payment/ })).toBeNull();
  answer();
  await orderPage();
  expect(discountOrder).toHaveBeenCalledOnce();
  expect(screen.getByRole('button', { name: /Charge/ }).textContent).toContain('$99.00');
});

it.each([
  ['was saved', true, 'Discount applied. New total: $99.00', null],
  ['was not saved', false, null, 'Failed to fetch'],
])('finds out whether a discount without an answer %s', async (_case, saved, success, failure) => {
  await reopen();
  const apply = await typeDiscount(10);
  await waitFor(() => expect(apply).toHaveProperty('disabled', false));
  toast.success.mockClear();
  discountOrder.mockImplementationOnce(async () => {
    if (saved) server.discount(10);
    throw new TypeError('Failed to fetch');
  });
  fireEvent.click(apply);
  await waitFor(() => expect(toast.success.mock.calls.length + toast.error.mock.calls.length).toBe(1));
  expect((success ? toast.success : toast.error).mock.calls).toEqual([[success ?? failure]]);
  expect(useCartStore.getState().orderDiscount?.value ?? 0).toBe(saved ? 10 : 0);
});

it('saves the cart before Multi payment charges the order', async () => {
  await reopen();
  await discount();
  useCartStore.getState().updateQuantity('41', 3);
  await tender('cash');
  expect(confirmButton().textContent).toContain('$154.00');
  fireEvent.click(screen.getByRole('button', { name: 'Multi-pay' }));
  expect(await screen.findAllByText('$154.00')).not.toHaveLength(0);
  expect(server.state.order.total).toBe(154);
});

it('closes the cart instead of opening Multi payment when its order is already paid', async () => {
  await reopen();
  await tender('cash');
  put.mockClear();
  server.state.status = 'paid';
  fireEvent.click(screen.getByRole('button', { name: 'Multi-pay' }));
  await waitFor(() => expect(useCartStore.getState().items).toHaveLength(0));
  expect(toast.success).toHaveBeenCalledWith(
    'Order #31 was already paid. Nothing was charged again. Its receipt is under Receipts.',
  );
  expect(put).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
});

it('leaves the order with its discount in Orders, where it is paid in full', async () => {
  await reopen();
  await discount();
  await payFromOrders();
  expect(server.state.order).toEqual({ discount: 10, total: 99, paid: 99, change: 0, drawer: 99 });
  expect(recordSplitCash).toHaveBeenCalledWith(99, '31');
});

/** Opens Split, by amount, with the even parts it proposes. */
async function splitByAmount() {
  fireEvent.click(await screen.findByRole('button', { name: 'Split Pay' }));
  fireEvent.click(await screen.findByRole('button', { name: 'By amount' }));
}

it('splits a reopened order by amount less its discount', async () => {
  await reopen();
  await discount();
  await splitByAmount();
  fireEvent.click(screen.getByRole('button', { name: 'Confirm Split' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await screen.findByText(/Receipts? page/);
  expect(processPayment.mock.calls.map(([request]) => request.amountPaid)).toEqual([99]);
  expect(server.state.order).toMatchObject({ total: 99, paid: 99, change: 0 });
});

it('shows the new total in Split before the parts are saved', async () => {
  await reopen();
  await splitByAmount();
  server.state.order.discount = 10;
  fireEvent.click(screen.getByRole('button', { name: 'Confirm Split' }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(TOTAL_CHANGED));
  await waitFor(() => expect(useCartStore.getState().total()).toBe(99));
  expect(screen.getByRole('button', { name: 'Confirm Split' })).toBeTruthy();
  expect(processPayment).not.toHaveBeenCalled();
});

it.each([
  ['less', 10, '$99.00', 'Collected payments exceed the amount due'],
  ['more', -10, '$121.00', null],
])('does not finalize Multi payment when the order comes to %s by now', async (_case, less, after, blocked) => {
  open('/payment/31');
  fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
  server.state.order.discount = less;
  server.save(server.state.lines);
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(TOTAL_CHANGED));
  expect(await screen.findAllByText(after)).not.toHaveLength(0);
  expect(processPayment).not.toHaveBeenCalled();
  expect(recordSplitCash).not.toHaveBeenCalled();
  toast.error.mockClear();
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  if (blocked) await waitFor(() => expect(toast.error).toHaveBeenCalledWith(blocked));
  expect(processPayment).not.toHaveBeenCalled();
});

it('keeps the cashier where they went while the discount was sent', async () => {
  await reopen();
  press('Enter');
  await screen.findByRole('button', { name: CONFIRM });
  const apply = await typeDiscount(10);
  await waitFor(() => expect(apply).toHaveProperty('disabled', false));
  let answer = () => {};
  discountOrder.mockImplementationOnce(() => new Promise(done => {
    answer = () => { server.discount(10); done({}); };
  }));
  fireEvent.click(apply);
  await screen.findByRole('button', { name: /Applying/ });
  fireEvent.click(screen.getByRole('button', { name: 'leave' }));
  expect(await screen.findByRole('button', { name: CONFIRM })).toHaveProperty('disabled', true);
  answer();
  await waitFor(() => expect(confirmButton().textContent).toContain('$99.00'));
  expect(toast.success).toHaveBeenCalledWith('Discount applied. New total: $99.00');
});

it.each([
  ['at 11%', 11],
  ['with the tax in their prices', 0],
])('charges three lines %s less 10% at the first press', async (_case, taxRate) => {
  server.open([
    { unitPrice: 4.35, quantity: 1, taxRate }, { unitPrice: 2.71, quantity: 3, taxRate }, { unitPrice: 3.99, quantity: 2, taxRate },
  ]);
  await reopen();
  await discount();
  await tender('cash');
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(toast.error).not.toHaveBeenCalled();
  const { total } = server.state.order;
  expect(booked(null)).toMatchObject({ sent: [total], stored: { paid: total, change: 0, drawer: total }, tillDrawer: [total] });
});

/** $3.75 with 10% tax is 4.125, and the server stores 4.12. */
const HALF_A_CENT: Line = { unitPrice: 3.75, quantity: 1, taxRate: 10 };
const halfCentSale = () => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 5, name: 'Tea', ...HALF_A_CENT });
};

it.each(['a new order', 'a reopened order'])('takes half a cent to the server\'s cent at once, for %s', async kind => {
  if (kind === 'a new order') {
    halfCentSale();
    open('/');
    await orderPage();
  } else {
    server.open([HALF_A_CENT]);
    await reopen();
  }
  await tender('cash');
  const asked = confirmButton().textContent;
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(toast.error).not.toHaveBeenCalled();
  expect(booked(asked)).toMatchObject({
    asked: 'Confirm Payment · $4.12',
    sent: [4.12],
    stored: { total: 4.12, paid: 4.12, change: 0, drawer: 4.12 },
    tillDrawer: [4.12],
  });
});

it.each(['cash', 'card'])('takes 5%% off a new sale of $2.50 to $2.38 by %s', async method => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 5, name: 'Tea', unitPrice: 2.5, discountPct: 5 });
  open('/');
  await orderPage();
  await tender(method);
  const asked = confirmButton().textContent;
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(toast.error).not.toHaveBeenCalled();
  const drawer = method === 'cash' ? 2.38 : 0;
  expect(booked(asked)).toMatchObject({
    asked: 'Confirm Payment · $2.38',
    sent: [2.38],
    stored: { total: 2.38, paid: 2.38, change: 0, drawer },
    tillDrawer: drawer ? [drawer] : [],
  });
});

it('splits a sale of half a cent into parts that make its total', async () => {
  halfCentSale();
  open('/');
  await orderPage();
  await splitByAmount();
  fireEvent.click(screen.getByRole('button', { name: 'Confirm Split' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await screen.findByText(/Receipts? page/);
  expect(toast.error).not.toHaveBeenCalled();
  expect(processPayment.mock.calls.map(([request]) => request.amountPaid)).toEqual([4.12]);
  expect(server.state.order).toMatchObject({ total: 4.12, paid: 4.12, change: 0 });
});

it('keeps an offline sale with the amount the server will store', async () => {
  halfCentSale();
  createOrder.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  open('/');
  await orderPage();
  await tender('cash');
  fireEvent.click(confirmButton());
  await waitFor(() => expect(useOfflineQueueStore.getState().queue).toHaveLength(1));
  expect(useOfflineQueueStore.getState().queue[0].tender?.amountPaid).toBe(4.12);
  expect(recordCashSale.mock.calls.map(([amount]) => amount)).toEqual([4.12]);
});
