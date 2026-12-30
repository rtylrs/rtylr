/**
 * A cashier reopens a saved order, gives a discount with F2 and takes the
 * payment. The screens are the real ones; the server is played here with the
 * rules of pos-orders: what a discount, a save and a payment store.
 */
import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useNavigate } from 'react-router-dom';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

interface Line { unitPrice: number; quantity: number; taxRate: number }
interface Stored {
  discount: number;
  total: number;
  paid?: number;
  change?: number;
  drawer?: number;
}
const server = vi.hoisted(() => {
  /** Two decimals, an exact half to the even cent, as the server writes its totals. */
  const cents = (value: number) =>
    Number.isInteger(value * 8) && !Number.isInteger(value * 4)
      ? (2 * Math.round(value * 50)) / 100
      : Number(value.toFixed(2));
  const sums = (lines: Line[]) => {
    const subtotal = lines.reduce((sum, line) => sum + line.unitPrice * line.quantity, 0);
    const tax = lines.reduce((sum, line) => sum + (line.unitPrice * line.quantity * line.taxRate) / 100, 0);
    return { subtotal, tax };
  };
  const state = { lines: [] as Line[], order: { discount: 0, total: 0 } as Stored };
  return {
    state,
    reset(unitPrice = 50) {
      this.open([{ unitPrice, quantity: 2, taxRate: 10 }]);
    },
    open(lines: Line[]) {
      const { subtotal, tax } = sums(lines);
      state.lines = lines;
      state.order = { discount: 0, total: cents(subtotal + tax) };
    },
    detail() {
      const { subtotal, tax } = sums(state.lines);
      const { discount, total } = state.order;
      return {
        order: {
          id: '31', orderNumber: '31', sessionId: '10', locationId: '1', status: 'pending', subtotal,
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
const createOrder = vi.hoisted(() => vi.fn());
const discountOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const put = vi.hoisted(() => vi.fn());
const print = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({
    discountOrder,
    processPayment,
    createOrder,
    getOrderDetail,
    getCurrentSession: async () => ({ hasOpenSession: true, session: { id: '10', locationId: '1' } }),
    listHeldOrders: async () => ({
      orders: [{
        ...server.detail().order, createdAt: '2026-10-01T10:00:00Z', customerId: '8', customerName: 'Rana',
      }],
    }),
    openOrderTicket: async () => ({}),
  }),
  createRestRouteClient: () => ({ put }),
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
vi.mock('./paymentHardware', () => ({ printReceiptAndOpenDrawer: print, openDrawer: vi.fn() }));

import { useKeyboardShortcuts } from '../../shared/hooks/useKeyboardShortcuts';
import { useCartStore } from '../../shared/stores/cartStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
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
  getOrderDetail.mockReset().mockImplementation(async () => server.detail());
  createOrder.mockImplementation(async (request: { items: Line[] }) => {
    server.save(request.items);
    return { orderId: '31', orderNumber: '31' };
  });
  useEmployeeSessionStore.setState(({ employee }) => ({
    employee: employee && {
      ...employee,
      capabilities: { ...employee.capabilities, canApplyDiscount: true, maxDiscountPct: 100 },
    },
  }));
  useCashDrawerStore.setState({ recordCashSale, recordSplitCash });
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

const CONFIRM = /^(Confirm Payment ·|Put .* on account)/;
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
const TOTAL_CHANGED = 'The total of this order has changed. Check the new total, then confirm again.';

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

it('takes a discount given after the first charge failed', async () => {
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 5, name: 'Cake', unitPrice: 50, quantity: 2, taxRate: 10 });
  open('/');
  await orderPage();
  processPayment.mockRejectedValueOnce(new Error('declined'));
  await tender('card');
  fireEvent.click(confirmButton());
  await waitFor(() => expect(toast.error).toHaveBeenCalledOnce());
  expect(useCartStore.getState().serverOrderId).toBe(31);

  await discount();
  await tender('card');
  const asked = confirmButton().textContent;
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(asked).toBe('Confirm Payment · $99.00');
  expect(server.state.order).toMatchObject({ total: 99, paid: 99, change: 0 });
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

it('leaves the order with its discount in Orders, where it is paid in full', async () => {
  await reopen();
  await discount();
  fireEvent.click(await orderPage());
  await screen.findByText('Orders page');
  cleanup();
  open('/payment/31');
  expect(await screen.findAllByText('$99.00')).not.toHaveLength(0);
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await screen.findByText(/Receipts? page/);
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

it('asks once, not for ever, when the server rounds half a cent the other way', async () => {
  server.open([{ unitPrice: 3.75, quantity: 1, taxRate: 10 }]);
  await reopen();
  await tender('cash');
  fireEvent.click(confirmButton());
  await waitFor(() => expect(confirmButton().textContent).toContain('$4.12'));
  await waitFor(() => expect(confirmButton()).toHaveProperty('disabled', false));
  fireEvent.click(confirmButton());
  await screen.findByText('Receipt page');
  expect(toast.error).toHaveBeenCalledOnce();
  expect(server.state.order).toMatchObject({ total: 4.12, paid: 4.12, change: 0 });
});
