/** The real payment page, cart and router. The ticket and the printer answer when the test says so. */
import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { I18nextProvider, setI18n } from 'react-i18next';
import { MemoryRouter, Route, Routes, useLocation, useNavigate } from 'react-router-dom';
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
vi.mock('./paymentHardware', async (original) => ({
  ...(await original<typeof import('./paymentHardware')>()),
  ...hardware,
}));
vi.mock('../loyalty/loyaltyWorkflow', () => ({ earnPointsAfterPayment: earnPoints }));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import { setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useCartStore } from '../../shared/stores/cartStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import i18n from '../../test/i18n';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { finishSale, NO_ANSWER_MS, PRINT_TURN_MS } from './finishSale';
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
const visited: string[] = [];
let goTo: (path: string) => void;
const Where = () => {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  goTo = (path) => act(() => void navigate(path));
  React.useEffect(() => {
    visited.push(pathname);
  }, [pathname]);
  return <span data-testid="where">{pathname}</span>;
};
let orderId = 700;
let ticket: ReturnType<typeof later<{ publicToken: string }>>;
let print: ReturnType<typeof later<{ kind: string; error?: string }>>;

beforeEach(() => {
  vi.clearAllMocks();
  // As in the app: the texts are known to its screens only.
  Reflect.apply(setI18n, null, [undefined]);
  visited.length = 0;
  resetTradeDrawer();
  openTradeDrawer();
  setActiveLocationScope(1);
  useSettingsStore.setState((state) => ({
    features: { ...state.features, cashDrawer: true, tables: false, tips: false },
    printer: { ...state.printer, name: 'Front', transport: 'windows', cashDrawerKick: true },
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
afterEach(async () => {
  // Sales print one after another: none may be left waiting for the next test.
  await ticket.answer({ publicToken: 'abc' });
  await print.answer({ kind: 'ok' });
  cleanup();
  setI18n(i18n);
  resetTradeDrawer();
  setActiveLocationScope(null);
});

function openPayment() {
  render(
    <I18nextProvider i18n={i18n}>
      <MemoryRouter initialEntries={['/payment']}>
        <Where />
        <Routes>
          <Route path="/payment" element={<Payment />} />
          <Route path="*" element={null} />
        </Routes>
      </MemoryRouter>
    </I18nextProvider>
  );
}

async function pay(method: 'cash' | 'card') {
  openPayment();
  await confirm(method);
}

async function confirm(method: 'cash' | 'card') {
  if (method === 'cash') {
    fireEvent.click(screen.getByText('Cash'));
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '10' } });
  } else {
    fireEvent.click(screen.getByText(/attest that you took this card payment/));
  }
  fireEvent.click(await screen.findByRole('button', { name: /Confirm Payment/ }));
  await waitFor(() => expect(cart().items).toHaveLength(0));
}

const EMPTY_SALE = {
  items: [],
  subtotal: 5,
  taxAmount: 0,
  discountAmount: 0,
  tipAmount: 0,
  total: 5,
  paymentMethod: 'Cash',
  amountPaid: 5,
  changeDue: 0,
  orderNumber: '42',
  businessName: 'Test Cafe',
};
const printed = (call: number) => hardware.printReceiptAndOpenDrawer.mock.calls[call][0];
const printCalls = (count: number) =>
  waitFor(() => expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledTimes(count));

describe('after a payment went through', () => {
  it.each([
    ['cash', true],
    ['card', false],
  ] as const)('shows the receipt at once and prints behind it (%s)', async (method, cash) => {
    await pay(method);
    await waitFor(() => expect(where()).toBe('/receipt'));
    expect(visited).not.toContain('/');
    expect(hardware.printReceiptAndOpenDrawer).not.toHaveBeenCalled();
    expect(hardware.openDrawer).toHaveBeenCalledTimes(cash ? 1 : 0);

    await ticket.answer({ publicToken: 'abc' });
    await printCalls(1);
    expect(printed(0)).toMatchObject({ total: 5, orderNumber: '42' });
    expect(printed(0).renniliUrl).toContain('abc');
    await print.answer({ kind: 'ok' });
    expect(where()).toBe('/receipt');
    expect(visited).not.toContain('/');
    expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledOnce();
    expect(toastMock.success).toHaveBeenCalledOnce();
    expect(toastMock.warning).not.toHaveBeenCalled();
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
    await waitFor(() => expect(where()).toBe('/receipt'));
    await printCalls(1);
    expect(printed(0)).toMatchObject({ total: 5 });
    expect(hardware.openDrawer).toHaveBeenCalledOnce();
    expect(server.openOrderTicket).not.toHaveBeenCalled();
  });

  it('names the order when the printer is off, and still opens the drawer', async () => {
    useSettingsStore.setState((state) => ({ printer: { ...state.printer, transport: 'network' } }));
    hardware.openDrawer.mockResolvedValue({ kind: 'drawer_failed', error: 'no answer' });
    await pay('cash');
    await ticket.answer({ publicToken: 'abc' });
    await printCalls(1);
    goTo('/');
    await print.answer({ kind: 'print_failed', error: 'no answer' });
    await waitFor(() => expect(toastMock.warning).toHaveBeenCalledTimes(2));
    expect(toastMock.warning.mock.calls.map(([text]) => text)).toEqual([
      'Order #42: receipt not printed. no answer',
      'Order #42: the cash drawer did not open. no answer',
    ]);
    expect(hardware.openDrawer).toHaveBeenCalledOnce();
    expect(where()).toBe('/');
  });

  it('prints two quick sales once each, in order, with their own lines', async () => {
    await pay('cash');
    await waitFor(() => expect(where()).toBe('/receipt'));

    const firstTicket = ticket;
    const secondTicket = later<{ publicToken: string }>();
    orderId += 1;
    server.createOrder.mockResolvedValue({ orderId: String(orderId), orderNumber: 'ORD-20261230-0043' });
    server.openOrderTicket.mockReturnValue(secondTicket.promise);
    act(() => cart().addItem({ productId: 2, name: 'Carrot cake', unitPrice: 7 } as never));
    goTo('/payment');
    await confirm('cash');
    await waitFor(() => expect(where()).toBe('/receipt'));

    // The second ticket is quicker, its receipt still waits for the first one.
    await secondTicket.answer({ publicToken: 'two' });
    expect(hardware.printReceiptAndOpenDrawer).not.toHaveBeenCalled();
    await firstTicket.answer({ publicToken: 'one' });
    await printCalls(1);
    expect(printed(0)).toMatchObject({ total: 5, orderNumber: '42', items: [{ name: 'Flat white' }] });
    await print.answer({ kind: 'ok' });
    await printCalls(2);
    expect(printed(1)).toMatchObject({ total: 7, orderNumber: '43', items: [{ name: 'Carrot cake' }] });
    expect(printed(1).items).toHaveLength(1);
  });

  describe('while the printer does not answer', () => {
    /** The next sale, paid while the receipt of the first is still with the printer. */
    async function nextSale(kickDrawer: boolean) {
      await pay('card');
      await ticket.answer({ publicToken: 'abc' });
      await printCalls(1);
      const scope = useRegisterSessionStore.getState().activeSession?.scope;
      if (!scope) throw new Error('Missing drawer');
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
      void finishSale({ scope, print: { ...printed(0), orderNumber: '43', kickDrawer } }, i18n.t);
    }
    const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
    afterEach(() => vi.useRealTimers());

    it('opens the drawer of the next sale at once where it has its own command', async () => {
      await nextSale(true);
      await pass(0);
      expect(hardware.openDrawer).toHaveBeenCalledOnce();
      expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledOnce();
      await pass(PRINT_TURN_MS);
      expect(printed(1)).toMatchObject({ orderNumber: '43', kickDrawer: false });
      expect(hardware.openDrawer).toHaveBeenCalledOnce();
      expect(toastMock.warning).not.toHaveBeenCalled();
    });

    it('says so early when the drawer hangs on the line of the printer, and tries in the end', async () => {
      useSettingsStore.setState((state) => ({ printer: { ...state.printer, transport: 'network' } }));
      await nextSale(true);
      await pass(NO_ANSWER_MS);
      expect(toastMock.warning.mock.calls).toEqual([
        ['The printer does not answer. The cash drawer for order #43 may open late.'],
      ]);
      expect(hardware.openDrawer).not.toHaveBeenCalled();
      await pass(PRINT_TURN_MS - NO_ANSWER_MS - 1);
      expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledOnce();
      await pass(1);
      expect(printed(1)).toMatchObject({ orderNumber: '43', kickDrawer: true });
    });

    it('tells the first cashier too, once', async () => {
      useSettingsStore.setState((state) => ({ printer: { ...state.printer, transport: 'network' } }));
      const scope = useRegisterSessionStore.getState().activeSession?.scope;
      if (!scope) throw new Error('Missing drawer');
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
      const { printer } = useSettingsStore.getState();
      void finishSale({ scope, print: { ...EMPTY_SALE, printer, kickDrawer: true } }, i18n.t);
      await pass(NO_ANSWER_MS - 1);
      expect(toastMock.warning).not.toHaveBeenCalled();
      await pass(1);
      expect(toastMock.warning.mock.calls).toEqual([
        ['The printer does not answer. The cash drawer for order #42 may open late.'],
      ]);
      await pass(PRINT_TURN_MS);
      expect(toastMock.warning).toHaveBeenCalledOnce();
    });

    it('says nothing when the printer was only busy', async () => {
      useSettingsStore.setState((state) => ({ printer: { ...state.printer, transport: 'network' } }));
      await nextSale(true);
      await print.answer({ kind: 'ok' });
      await pass(PRINT_TURN_MS);
      expect(hardware.printReceiptAndOpenDrawer).toHaveBeenCalledTimes(2);
      expect(toastMock.warning).not.toHaveBeenCalled();
    });
  });

  describe('a cash sale kept without a connection', () => {
    /** Pays, and does this in the moment the sale is stored. */
    async function payWhile(happens: () => void) {
      server.createOrder.mockRejectedValue(new TypeError('Failed to fetch'));
      const stop = useOfflineQueueStore.subscribe(({ queue }) => {
        if (queue.length > 0) happens();
      });
      await pay('cash');
      stop();
      expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
      expect(useReceiptsStore.getState().receipts).toHaveLength(1);
    }

    it('prints, opens the drawer and tells the change when its screen was left', async () => {
      await payWhile(() => goTo('/orders'));
      await printCalls(1);
      expect(printed(0)).toMatchObject({ total: 5, changeDue: 5 });
      expect(hardware.openDrawer).toHaveBeenCalledOnce();
      expect(toastMock.warning.mock.calls).toEqual([
        [
          'Cash order saved offline. It will sync when connection returns.',
          expect.objectContaining({ description: 'Change: $5.00. Its receipt is under Receipts.' }),
        ],
      ]);
      expect(where()).toBe('/orders');
    });

    it('prints nothing on the till of the next person', async () => {
      await payWhile(() => openTradeDrawer(10, '4'));
      await act(async () => {
        await new Promise((done) => setTimeout(done, 20));
      });
      expect(hardware.printReceiptAndOpenDrawer).not.toHaveBeenCalled();
      expect(hardware.openDrawer).not.toHaveBeenCalled();
      expect(toastMock.warning).toHaveBeenCalledExactlyOnceWith(
        'Cash order saved offline. It will sync when connection returns.',
        undefined
      );
    });
  });

  it('prints also when the till locked itself meanwhile', async () => {
    await pay('cash');
    act(() => useEmployeeSessionStore.getState().endSession());
    await ticket.answer({ publicToken: 'abc' });
    await printCalls(1);
  });

  it.each([
    ['the register was closed', () => useRegisterSessionStore.getState().setStatus('none')],
    ['another person signed in', () => void openTradeDrawer(10, '4')],
    [
      'another person was at the till in between',
      () => {
        openTradeDrawer(10, '4');
        openTradeDrawer(10, '3');
      },
    ],
  ])('prints nothing and says nothing when %s', async (_reason, change) => {
    await pay('cash');
    await waitFor(() => expect(where()).toBe('/receipt'));
    await act(async () => {
      await Promise.resolve();
    });
    toastMock.success.mockClear();
    hardware.openDrawer.mockClear();
    act(change);
    await ticket.answer({ publicToken: 'abc' });
    // The queue is empty again once a later sale could print.
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(hardware.printReceiptAndOpenDrawer).not.toHaveBeenCalled();
    expect(hardware.openDrawer).not.toHaveBeenCalled();
    expect(toastMock.warning).not.toHaveBeenCalled();
  });
});

it('goes back to the sale when the cart is emptied without a payment', async () => {
  openPayment();
  act(() => cart().newOrder());
  await waitFor(() => expect(where()).toBe('/'));
  expect(server.createOrder).not.toHaveBeenCalled();
});
