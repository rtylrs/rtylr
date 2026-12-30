import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useLocation, useNavigate } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const server = vi.hoisted(() => ({
  createOrder: vi.fn(),
  getOrderDetail: vi.fn(),
  processPayment: vi.fn(),
  settleGiftPayment: vi.fn(),
  getGiftCardByCode: vi.fn(),
  getCurrentSession: vi.fn(),
  persistResumedOrder: vi.fn(),
}));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn() }));
const earnPoints = vi.hoisted(() => vi.fn());
const print = vi.hoisted(() => vi.fn());
const openDrawer = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => server,
}));
vi.mock('@voxire/config', async (original) => ({
  ...(await original<typeof import('@voxire/config')>()),
  useFeatureFlag: () => true,
}));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../menu-items/useMenuItems', () => ({
  useMenuItems: () => ({ items: [], categories: [] }),
}));
vi.mock('qrcode', () => ({ default: { toCanvas: vi.fn(() => Promise.resolve()) } }));
vi.mock('./paymentHardware', async (original) => ({
  ...(await original<typeof import('./paymentHardware')>()),
  printReceiptAndOpenDrawer: print,
  openDrawer,
}));
vi.mock('../loyalty/loyaltyWorkflow', () => ({ earnPointsAfterPayment: earnPoints }));
vi.mock('../rennili/counterTicket', () => ({
  isCounterTicketOrder: () => false,
  openCounterTicket: vi.fn(),
}));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
vi.mock('../orders/orderCompatWorkflow', async (original) => ({
  ...(await original<typeof import('../orders/orderCompatWorkflow')>()),
  persistResumedOrder: server.persistResumedOrder,
}));

import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { useCartStore } from '../../shared/stores/cartStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { type TillCurrency, useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import POS from '../pos';
import Payment from './index';

const ORDER = 601;
const cart = () => useCartStore.getState();
const receipts = () => useReceiptsStore.getState().receipts;
const paidMessage = () => toastMock.success.mock.calls[0]?.[0];
const paidDetails = () => toastMock.success.mock.calls[0]?.[1]?.description;
const cashSales = () =>
  useCashDrawerStore.getState().movements.filter((movement) => movement.type === 'sale');

interface Reply {
  ok: () => void;
  lost: () => void;
}

let go: (path: string) => void;

function Where(): React.JSX.Element {
  const { pathname } = useLocation();
  go = useNavigate();
  return <output data-testid="where">{pathname}</output>;
}

/** The till's own payment and sale screens. Every other screen is only a name here. */
function openTill(at = '/payment') {
  return render(
    <MemoryRouter initialEntries={[at]}>
      <Where />
      <Routes>
        <Route path="/" element={<POS />} />
        <Route path="/payment" element={<Payment />} />
        <Route path="*" element={null} />
      </Routes>
    </MemoryRouter>
  );
}

const where = () => screen.getByTestId('where').textContent;

async function goBackToSale(): Promise<void> {
  fireEvent.click(screen.getByRole('button', { name: /Back to POS/ }));
  await waitFor(() => expect(where()).toBe('/'));
}

/** The charge reaches the server and is paid there; the test decides on the answer. */
function holdAnswer(call: ReturnType<typeof vi.fn>, body: unknown): Reply {
  let ok!: () => void;
  let lost!: () => void;
  call.mockImplementationOnce(
    () =>
      new Promise((resolve, reject) => {
        ok = () => resolve(body);
        lost = () => reject(new TypeError('Failed to fetch'));
      })
  );
  return { ok: () => ok(), lost: () => lost() };
}

function savedOrder(change: Record<string, unknown> = {}) {
  const { items } = cart();
  const total = items.reduce((sum, item) => sum + item.unitPrice * item.quantity, 0);
  return {
    order: {
      id: String(ORDER),
      ownerId: '101',
      orderNumber: 'ORD-601',
      sessionId: '10',
      locationId: '1',
      status: 'paid',
      paymentStatus: 'paid',
      paymentMethod: 'cash',
      total,
      amountPaid: total,
      changeDue: 0,
      paidAt: '2026-12-29T18:00:00Z',
      items: items.map((item, index) => ({
        id: String(index + 1),
        menuItemId: String(item.productId),
        name: item.name,
        quantity: item.quantity,
        unitPrice: item.unitPrice,
      })),
      ...change,
    },
  };
}

function addCoffee(price: number): void {
  cart().addItem({ productId: 1, name: 'Flat white', unitPrice: price } as never);
}

function addCake(price: number): void {
  cart().addItem({ productId: 2, name: 'Cake', unitPrice: price } as never);
}

async function charge(
  method: 'cash' | 'on_account' | 'card' | 'gift_card',
  price = 4
): Promise<void> {
  if (method === 'cash') {
    fireEvent.click(screen.getByRole('button', { name: 'Cash' }));
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: String(price) } });
  } else if (method === 'on_account') {
    fireEvent.click(screen.getByRole('button', { name: 'On account' }));
  } else if (method === 'gift_card') {
    fireEvent.click(screen.getByRole('button', { name: 'Gift Card' }));
    fireEvent.change(screen.getByPlaceholderText('GC-XXXX-XXXX'), { target: { value: 'GIFT-1' } });
    fireEvent.click(screen.getByRole('button', { name: 'Verify' }));
    await waitFor(() => expect(server.getGiftCardByCode).toHaveBeenCalled());
  } else {
    fireEvent.click(screen.getByText('Tap to attest that you took this card payment yourself'));
  }
  const button = await screen.findByRole('button', { name: /Confirm Payment ·|on account$/ });
  await waitFor(() => expect(button).toHaveProperty('disabled', false));
  const confirm = screen
    .getAllByRole('button')
    .find((one) => /^(Confirm Payment ·|Put .+ on account$)/.test(one.textContent ?? ''));
  fireEvent.click(confirm as HTMLElement);
}

beforeEach(() => {
  vi.clearAllMocks();
  // Clearing keeps answers that were queued with mockImplementationOnce.
  Object.values(server).forEach((call) => call.mockReset());
  resetTradeDrawer();
  openTradeDrawer();
  setActiveLocationScope(1);
  useSettingsStore.setState((state) => ({
    features: { ...state.features, giftCards: true, cashDrawer: false, tables: false },
  }));
  cart().newOrder();
  useReceiptsStore.setState({ receipts: [] });
  useCashDrawerStore.setState({ movements: [] });
  useTillCurrencyStore.setState({ currencies: [], drawerCurrency: null });
  cart().setCustomer(5, 'Rania');
  server.getCurrentSession.mockResolvedValue({
    hasOpenSession: true,
    session: { id: '10', locationId: '1' },
  });
  server.createOrder.mockResolvedValue({ orderId: String(ORDER), orderNumber: 'ORD-601' });
  server.getOrderDetail.mockImplementation(async () => savedOrder());
  server.processPayment.mockResolvedValue({ message: 'ok' });
  server.settleGiftPayment.mockResolvedValue({ orderId: String(ORDER) });
  server.getGiftCardByCode.mockResolvedValue({
    giftCard: { code: 'GIFT-1', isActive: true, currentBalance: 10_000_000 },
  });
  server.persistResumedOrder.mockResolvedValue(undefined);
  earnPoints.mockResolvedValue(null);
  print.mockResolvedValue({ kind: 'ok' });
  openDrawer.mockResolvedValue({ kind: 'ok' });
});

afterEach(() => {
  cleanup();
  setActiveLocationScope(null);
  resetTradeDrawer();
});

describe.each([
  ['dollars', 4],
  ['lira', 358_000],
])('a sale in %s whose payment goes through', (_currency, price) => {
  it.each(['cash', 'card', 'on_account', 'gift_card'] as const)(
    'is finished once when the cashier has left the payment screen (%s)',
    async (method) => {
      addCoffee(price);
      const call = method === 'gift_card' ? server.settleGiftPayment : server.processPayment;
      const answer = holdAnswer(call, method === 'gift_card' ? { orderId: String(ORDER) } : {});
      openTill();
      await charge(method, price);
      await waitFor(() => expect(call).toHaveBeenCalledOnce());

      await goBackToSale();
      answer.ok();

      await waitFor(() => expect(cart().items).toHaveLength(0));
      expect(cart().serverOrderId).toBeNull();
      expect(receipts().map((receipt) => [receipt.id, receipt.total])).toEqual([['601', price]]);
      expect(cashSales().map((sale) => sale.amount)).toEqual(method === 'cash' ? [price] : []);
      expect(earnPoints).toHaveBeenCalledOnce();
      expect(paidMessage()).toBe('Order #ORD-601 is paid.');
      expect(where()).toBe('/');
      expect(call).toHaveBeenCalledOnce();
    }
  );

  it('is not charged again after a lost answer', async () => {
    addCoffee(price);
    const answer = holdAnswer(server.processPayment, {});
    openTill();
    await charge('cash', price);
    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    answer.lost();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(cart().items).toHaveLength(1);

    await charge('cash', price);

    await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(cart().serverOrderId).toBeNull();
    expect(server.processPayment).toHaveBeenCalledOnce();
    expect(server.persistResumedOrder).not.toHaveBeenCalled();
    expect(server.createOrder).toHaveBeenCalledOnce();
    expect(receipts()).toHaveLength(1);
    expect(toastMock.success).toHaveBeenCalledWith(expect.stringContaining('already paid'));
  });

  it('is not charged again when the PIN lock came in between', async () => {
    addCoffee(price);
    const answer = holdAnswer(server.processPayment, {});
    const locked = openTill();
    await charge('cash', price);
    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    const { employee } = useEmployeeSessionStore.getState();
    useEmployeeSessionStore.setState({ employee: null, isActive: false });
    locked.unmount();
    answer.ok();
    await new Promise((resolve) => setTimeout(resolve, 50));
    // Nobody is signed in: the sale is left for the cashier who comes back.
    expect(cart().items).toHaveLength(1);
    expect(receipts()).toHaveLength(0);

    useEmployeeSessionStore.setState({ employee, isActive: true });
    openTradeDrawer();
    openTill();
    await charge('cash', price);

    await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(server.processPayment).toHaveBeenCalledOnce();
    expect(receipts()).toHaveLength(1);
  });

  it('keeps what was added after it was paid, and charges nothing', async () => {
    addCoffee(price);
    const paid = savedOrder();
    server.getOrderDetail.mockResolvedValue(paid);
    const answer = holdAnswer(server.processPayment, {});
    const first = openTill();
    await charge('cash', price);
    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    await goBackToSale();
    addCake(price);
    answer.ok();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(cart().items).toHaveLength(2);
    expect(cart().serverOrderId).toBe(ORDER);
    expect(paidMessage()).toBe('Order #ORD-601 is paid.');
    expect(receipts()).toHaveLength(0);

    first.unmount();
    openTill();
    await charge('cash', price * 2);

    const notice = await screen.findByRole('alert');
    expect(notice.textContent).toContain('ORD-601');
    expect(server.processPayment).toHaveBeenCalledOnce();
    expect(server.persistResumedOrder).not.toHaveBeenCalled();
    expect(cart().items).toHaveLength(2);

    fireEvent.click(screen.getByRole('button', { name: 'Start a new order' }));
    expect(cart().items).toHaveLength(0);
    expect(cart().serverOrderId).toBeNull();
  });
});

describe('leaving the payment screen while the server is answering', () => {
  async function chargeThenLeave(at = '/payment', received = 4, price = 4) {
    addCoffee(price);
    const answer = holdAnswer(server.processPayment, {});
    openTill(at);
    if (at !== '/payment') fireEvent.click(await screen.findByRole('button', { name: /^Charge/ }));
    await charge('cash', received);
    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    return answer;
  }

  it('finishes the sale of a table, although the sale screen lets go of the table', async () => {
    useSettingsStore.setState((state) => ({ features: { ...state.features, tables: true } }));
    const answer = await chargeThenLeave('/?table=5');
    expect(cart().tableNumber).toBe('5');
    await goBackToSale();
    expect(cart().tableNumber).toBeNull();
    answer.ok();
    await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(receipts()).toHaveLength(1);
    expect(cashSales()).toHaveLength(1);
  });

  it.each([
    ['another screen of the menu', '/orders', () => undefined],
    ['the customers, to pick another one', '/customer-lookup', () => cart().setCustomer(6, 'Jana')],
  ])('finishes the sale from %s', async (_screen, path, change) => {
    const answer = await chargeThenLeave();
    act(() => {
      go(path);
      change();
    });
    answer.ok();
    await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(receipts()).toHaveLength(1);
    expect(cashSales()).toHaveLength(1);
    expect(where()).toBe(path);
  });

  it.each([
    ['comes', true],
    ['is lost', false],
  ])(
    'charges once when the cashier comes back and charges again before the answer %s',
    async (_what, comes) => {
      const answer = await chargeThenLeave();
      await goBackToSale();
      fireEvent.click(screen.getByRole('button', { name: /^Charge/ }));
      await waitFor(() => expect(where()).toBe('/payment'));
      await charge('cash');
      if (comes) answer.ok();
      else answer.lost();
      await waitFor(() => expect(cart().items).toHaveLength(0));
      expect(server.processPayment).toHaveBeenCalledOnce();
      expect(server.createOrder).toHaveBeenCalledOnce();
      expect(receipts()).toHaveLength(1);
    }
  );

  it('tells the change, and to open the drawer by hand where the till cannot', async () => {
    const answer = await chargeThenLeave('/payment', 10);
    await goBackToSale();
    answer.ok();
    await waitFor(() => expect(toastMock.success).toHaveBeenCalled());
    expect(paidDetails()).toMatch(/^Change: \$6\.00\. Open the cash drawer by hand\. /);
    expect(paidDetails()).toContain('Receipts');
  });

  it('prints and opens the drawer by itself where the till can', async () => {
    useSettingsStore.setState((state) => ({
      features: { ...state.features, cashDrawer: true },
      printer: { ...state.printer, name: 'Front', transport: 'windows', cashDrawerKick: true },
    }));
    const answer = await chargeThenLeave('/payment', 10);
    await goBackToSale();
    answer.ok();
    await waitFor(() => expect(print).toHaveBeenCalledOnce());
    expect(openDrawer).toHaveBeenCalledOnce();
    expect(paidDetails()).toBe('Change: $6.00. Its receipt is under Receipts.');
    expect(where()).toBe('/');
  });

  const DOLLAR: TillCurrency = { code: 'USD', minorUnits: 2, rate: '1' };
  const LIRA: TillCurrency = { code: 'LBP', minorUnits: 2, rate: '89500' };
  const DINAR: TillCurrency = { code: 'KWD', minorUnits: 3, rate: '1' };

  it.each([
    ['LBP', LIRA, 358_000, 400_000, 'LBP 42,000'],
    ['KWD', DINAR, 1.25, 5, 'KWD 3.750'],
  ])(
    'tells the change of a till with only %s in that currency',
    async (code, currency, price, received, change) => {
      useTillCurrencyStore.setState({ currencies: [currency], drawerCurrency: code });
      const answer = await chargeThenLeave('/payment', received, price);
      await goBackToSale();
      answer.ok();
      await waitFor(() => expect(toastMock.success).toHaveBeenCalled());
      expect(paidDetails().replace(/\u00a0/g, ' ')).toContain(`Change: ${change}. `);
    }
  );

  it('tells the change in the other currency the cashier picked', async () => {
    useTillCurrencyStore.setState({ currencies: [DOLLAR, LIRA], drawerCurrency: 'USD' });
    addCoffee(4);
    const answer = holdAnswer(server.processPayment, {});
    openTill();
    fireEvent.click(screen.getByRole('button', { name: 'Cash' }));
    fireEvent.change(screen.getByLabelText('Amount in USD'), { target: { value: '10' } });
    const picker = screen.getByRole('group', { name: 'Change in' });
    fireEvent.click(within(picker).getByRole('button', { name: /LBP/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Confirm Payment/ }));
    await waitFor(() => expect(server.processPayment).toHaveBeenCalledOnce());
    await goBackToSale();
    answer.ok();
    await waitFor(() => expect(toastMock.success).toHaveBeenCalled());
    expect(paidDetails().replace(/\u00a0/g, ' ')).toContain('Change: LBP 537,000. ');
  });

  it.each([
    ['cleared', () => cart().clearCart()],
    ['added to', () => addCake(6)],
    ['given a tip', () => cart().setTip(1)],
  ])('says that the order is paid when the cart was %s meanwhile', async (_what, change) => {
    const answer = await chargeThenLeave();
    await goBackToSale();
    change();
    const { items } = cart();
    answer.ok();
    await waitFor(() => expect(paidMessage()).toBe('Order #ORD-601 is paid.'));
    expect(toastMock.error).not.toHaveBeenCalled();
    expect(cart().items).toBe(items);
  });
});

describe('a resumed order', () => {
  it('that is still open is saved and charged as before', async () => {
    addCoffee(4);
    cart().setServerOrderId(ORDER);
    server.getOrderDetail.mockResolvedValue(
      savedOrder({ status: 'pending', paymentStatus: 'unpaid', amountPaid: 0, paidAt: '' })
    );
    openTill();
    await charge('cash');
    await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(server.persistResumedOrder).toHaveBeenCalledOnce();
    expect(server.processPayment).toHaveBeenCalledOnce();
  });

  it('that was paid in an earlier drawer is closed without a charge', async () => {
    addCoffee(4);
    cart().setServerOrderId(ORDER);
    server.getOrderDetail.mockResolvedValue(savedOrder({ sessionId: '9' }));
    openTill();
    await charge('cash');
    await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(server.processPayment).not.toHaveBeenCalled();
  });

  it.each([
    ['another business', { ownerId: '102' }],
    ['another location', { locationId: '2' }],
  ])('of %s is neither closed nor charged', async (_whose, change) => {
    addCoffee(4);
    cart().setServerOrderId(ORDER);
    server.getOrderDetail.mockResolvedValue(savedOrder(change));
    openTill();
    await charge('cash');
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(cart().items).toHaveLength(1);
    expect(receipts()).toHaveLength(0);
    expect(server.processPayment).not.toHaveBeenCalled();
  });

  it.each([
    ['closed when the server gave its item another name', '1', 'Flat White 250 ml', 0],
    ['kept when another item has the same name and price', '9', 'Flat white', 1],
  ])('is %s', async (_what, menuItemId, name, left) => {
    addCoffee(4);
    cart().setServerOrderId(ORDER);
    const paid = savedOrder();
    Object.assign(paid.order.items[0], { menuItemId, name });
    server.getOrderDetail.mockResolvedValue(paid);
    openTill();
    await charge('cash');
    if (left) expect((await screen.findByRole('alert')).textContent).toContain('ORD-601');
    else await waitFor(() => expect(cart().items).toHaveLength(0));
    expect(cart().items).toHaveLength(left);
    expect(server.processPayment).not.toHaveBeenCalled();
  });
});
