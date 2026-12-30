/**
 * The "By amount" split summed each field with parseFloat, which stops at the
 * first character it cannot parse. In a French terminal "12,50" summed as 12,
 * so the screen showed a sum 100x below what the operator had typed and would
 * have split a ticket that does not add up.
 */
import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const getCurrentSession = vi.hoisted(() => vi.fn());
const persist = vi.hoisted(() => vi.fn());
const splitOrder = vi.hoisted(() => vi.fn());
const createOrder = vi.hoisted(() => vi.fn());
const getOrderDetail = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const routeParams = vi.hoisted(() => ({ orderId: '42' as string | undefined }));
const toastMock = vi.hoisted(() => ({ error: vi.fn(), success: vi.fn(), warning: vi.fn() }));
const cartState = vi.hoisted(() => ({
  items: [] as Array<Record<string, unknown>>,
  total: (): number => 25,
  tipAmount: 0,
  serverOrderId: 42 as number | null,
  setServerOrderId: vi.fn(),
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  removeItem: vi.fn(),
  customerId: null as number | null,
  customerName: null as string | null,
  orderType: 'dine_in',
  tableId: null as number | null,
  notes: '',
  kitchenNotes: '',
}));

vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'OrderServiceClient'
      ? { createOrder, getOrderDetail }
      : { splitOrder, getCurrentSession },
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
  useParams: () => routeParams,
}));

vi.mock('sonner', () => ({
  toast: toastMock,
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('../../shared/stores/cartStore', () => ({
  useCartStore: Object.assign((selector: (state: unknown) => unknown) => selector(cartState), {
    getState: () => cartState,
  }),
}));

vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (state: unknown) => unknown) =>
    selector({ features: { tables: true } }),
}));

vi.mock('../orders/orderCompatWorkflow', () => ({
  buildOrderCompatPayload: vi.fn(),
  buildResumeOrderPayload: vi.fn(),
  createOrderCompat: vi.fn(),
  persistResumedOrder: persist,
  requiresCompatOrder: () => false,
}));

import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { discoverRegister } from '../open-session/registerDiscovery';
import SplitBillScreen from './SplitBill';
import { switchLanguage } from '../../test/i18n';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';

/** Opens the amount mode and returns its inputs, left-to-right. */
function openAmountMode(modeLabel = 'By amount'): HTMLInputElement[] {
  render(<SplitBillScreen />);
  fireEvent.click(screen.getByText(modeLabel));
  return screen.getAllByRole('spinbutton') as HTMLInputElement[];
}

describe('SplitBill amount mode', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('sums a French amount at its true value, not at the truncated one', async () => {
    await switchLanguage('fr');
    const [first, second] = openAmountMode('Par montant');

    fireEvent.change(first, { target: { value: '12,50' } });
    fireEvent.change(second, { target: { value: '12,50' } });

    // 12 + 12 = 24 read by parseFloat, against a $25.00 ticket.
    expect(Number.parseFloat('12,50')).toBe(12);
    expect(screen.getByText(/Somme/).textContent).toContain('25.00');
    expect(screen.getByText(/Somme/).textContent).not.toContain('24.00');
  });

  it('sums an English amount at its true value', () => {
    const [first, second] = openAmountMode();

    fireEvent.change(first, { target: { value: '12.50' } });
    fireEvent.change(second, { target: { value: '12.50' } });

    expect(screen.getByText(/Sum:/).textContent).toContain('25.00');
  });

  it('flags a genuine mismatch instead of hiding it', () => {
    const [first, second] = openAmountMode();

    fireEvent.change(first, { target: { value: '10' } });
    fireEvent.change(second, { target: { value: '10' } });

    expect(screen.getByText(/must match the total/)).toBeTruthy();
  });

  it('keeps the amount the operator typed on screen', async () => {
    await switchLanguage('fr');
    const [first] = openAmountMode('Par montant');

    fireEvent.change(first, { target: { value: '12,50' } });

    expect(first.value).toBe('12,50');
  });

  it('reads a grouped French amount with its thousands separator', async () => {
    await switchLanguage('fr');
    const [first, second] = openAmountMode('Par montant');

    fireEvent.change(first, { target: { value: '1.234,50' } });
    fireEvent.change(second, { target: { value: '0,00' } });

    expect(screen.getByText(/doit correspondre au total/)).toBeTruthy();
    expect(screen.getByText(/Somme/).textContent).toContain('1,234.50');
  });

  it('refuses to confirm amounts that do not make the total, or a part of nothing', () => {
    const [first, second] = openAmountMode();
    fireEvent.change(first, { target: { value: '10' } });

    const confirm = screen.getByText('Confirm Split') as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);

    fireEvent.change(first, { target: { value: '25' } });
    fireEvent.change(second, { target: { value: '0' } });
    expect(confirm.disabled).toBe(true);
    expect(screen.getByText('Every part needs an amount.')).toBeTruthy();
  });

  it.each([
    ['By amount', 'en', 'An amount can have two decimals at most.'],
    ['حسب المبلغ', 'ar', 'يمكن أن يحتوي المبلغ على منزلتين عشريتين كحد أقصى.'],
    ['Par montant', 'fr', 'Un montant peut avoir deux décimales au maximum.'],
  ] as const)('says why parts with three decimals cannot be confirmed (%s)', async (mode, language, reason) => {
    await switchLanguage(language);
    try {
      const [first, second] = openAmountMode(mode);
      expect(screen.queryByText(reason)).toBeNull();
      fireEvent.change(first, { target: { value: '8.335' } });
      fireEvent.change(second, { target: { value: '16.665' } });
      expect(screen.getByText(reason)).toBeTruthy();
    } finally {
      await switchLanguage('en');
    }
  });

  it.each([
    { currency: 'USD', total: 10, parts: ['3.34', '3.33', '3.33'] },
    { currency: 'LBP', total: 100_000, parts: ['33334.00', '33333.00', '33333.00'] },
    { currency: 'KWD', total: 10, parts: ['3.34', '3.33', '3.33'] },
    { currency: 'KWD', total: 2.3, parts: ['0.78', '0.76', '0.76'] },
  ])('offers even parts of $total $currency that make the exact total', ({ currency, total, parts }) => {
    useTillCurrencyStore.setState({ drawerCurrency: currency });
    const before = cartState.total;
    cartState.total = () => total;
    try {
      render(<SplitBillScreen />);
      fireEvent.click(screen.getByRole('button', { name: '+' }));
      fireEvent.click(screen.getByText('By amount'));
      const values = (screen.getAllByRole('spinbutton') as HTMLInputElement[]).map((input) => input.value);
      expect(values).toEqual(parts);
      expect((screen.getByText('Confirm Split') as HTMLButtonElement).disabled).toBe(false);
    } finally {
      cartState.total = before;
      useTillCurrencyStore.getState().clear();
    }
  });
});

describe('SplitBill new order confirm flow', () => {
  beforeEach(() => {
    resetTradeDrawer();
    openTradeDrawer(9, '7', 7);
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '9', locationId: '7' } });
    cartState.setServerOrderId.mockImplementation((id: number) => { cartState.serverOrderId = id; });
    routeParams.orderId = 'current';
    cartState.serverOrderId = null;
    cartState.items = [
      {
        id: 'local-1',
        lineId: 'local-1',
        productId: 101,
        name: 'Espresso',
        unitPrice: 4,
        price: 4,
        quantity: 1,
        modifiers: [],
        discountPct: 0,
        discountAmount: 0,
        taxRate: 0,
        status: 'pending',
      },
      {
        id: 'local-2',
        lineId: 'local-2',
        productId: 102,
        name: 'Croissant',
        unitPrice: 5,
        price: 5,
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
    resetTradeDrawer();
    vi.useRealTimers();
    routeParams.orderId = '42';
    cartState.serverOrderId = 42;
    cartState.items = [];
  });

  beforeEach(() => {
    createOrder.mockResolvedValue({ orderId: '300', orderNumber: 'ORD-300' });
    getOrderDetail.mockResolvedValue({
      order: {
        id: '300', sessionId: '9', locationId: '7',
        items: [
          { id: '901', menuItemId: '101', name: 'Espresso', quantity: 1 },
          { id: '902', menuItemId: '102', name: 'Croissant', quantity: 1 },
        ],
      },
    });
    splitOrder.mockResolvedValue({ orderIds: ['501', '502'] });
  });

  function confirm() {
    render(<SplitBillScreen />);
    const selects = screen.getAllByRole('combobox');
    fireEvent.change(selects[1], { target: { value: '1' } });
    fireEvent.click(screen.getByText('Confirm Split'));
  }

  it('saves a new order, splits it on the server, clears cart, and navigates to pay ticket 1', async () => {
    confirm();
    await waitFor(() => {
      expect(splitOrder).toHaveBeenCalledWith({
        orderId: '300',
        splits: [{ itemIds: ['901'] }, { itemIds: ['902'] }],
      }, expect.objectContaining({ headers: expect.objectContaining({ 'X-Business-Id': '101' }) }));
    });

    expect(createOrder).toHaveBeenCalledTimes(1);
    expect(cartState.newOrder).toHaveBeenCalledTimes(1);
    expect(navigate).toHaveBeenCalledWith('/payment/501', {
      state: { splitTickets: ['501', '502'], splitIndex: 0 },
    });
  });

  it.each([
    ['unchanged', 9, 1],
    ['changed since', 4, 0],
  ])('never splits an order that is already paid (%s)', async (_cart, paidTotal, closed) => {
    cartState.serverOrderId = 300;
    cartState.total = () => 9;
    getOrderDetail.mockResolvedValue({
      order: {
        id: '300', sessionId: '9', locationId: '7', orderNumber: 'ORD-300',
        status: 'paid', paymentStatus: 'paid', paymentMethod: 'card', total: paidTotal, amountPaid: paidTotal,
        items: [
          { id: '901', menuItemId: '101', name: 'Espresso', quantity: 1 },
          { id: '902', menuItemId: '102', name: 'Croissant', quantity: 1 },
        ],
      },
    });
    confirm();
    if (closed) await waitFor(() => expect(cartState.newOrder).toHaveBeenCalledOnce());
    else expect((await screen.findByRole('alert')).textContent).toContain('ORD-300');
    expect(cartState.newOrder).toHaveBeenCalledTimes(closed);
    expect(persist).not.toHaveBeenCalled();
    expect(splitOrder).not.toHaveBeenCalled();
    cartState.total = () => 25;
  });

  it('splits an order that was saved again by its new item numbers', async () => {
    cartState.serverOrderId = 300;
    const before = await getOrderDetail();
    getOrderDetail.mockClear();
    persist.mockImplementation(async () => {
      // Saving an order gives its items new numbers.
      getOrderDetail.mockResolvedValue({
        order: {
          ...before.order,
          total: cartState.total(),
          items: before.order.items.map((item: { id: string }) => ({ ...item, id: `1${item.id}` })),
        },
      });
    });
    confirm();
    await waitFor(() => expect(splitOrder).toHaveBeenCalledOnce());
    expect(persist).toHaveBeenCalledOnce();
    expect(splitOrder.mock.calls[0][0]).toEqual({
      orderId: '300',
      splits: [{ itemIds: ['1901'] }, { itemIds: ['1902'] }],
    });
    persist.mockReset();
  });

  it('splits by items the same way, naming the splits', async () => {
    render(<SplitBillScreen />);
    fireEvent.click(screen.getByText('By items'));
    const button = screen.getByText('Confirm Split') as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(screen.getByText('Put items in at least two splits to confirm.')).toBeTruthy();

    fireEvent.change(screen.getAllByRole('combobox')[1], { target: { value: '1' } });
    expect(screen.getAllByText('Split 2').length).toBeGreaterThan(0);
    fireEvent.click(button);

    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/payment/501', {
      state: { splitTickets: ['501', '502'], splitIndex: 0 },
    }));
    expect(splitOrder.mock.calls[0][0]).toEqual({
      orderId: '300',
      splits: [{ itemIds: ['901'] }, { itemIds: ['902'] }],
    });
  });

  it('does not split a discounted order by items, which would lose the discount', async () => {
    const detail = await getOrderDetail();
    getOrderDetail.mockResolvedValue({ order: { ...detail.order, discountAmount: 1 } });
    confirm();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalledWith(
      'This order has a discount, which a split by seat or items would lose. Split it by amount.',
    ));
    expect(splitOrder).not.toHaveBeenCalled();
    expect(cartState.newOrder).not.toHaveBeenCalled();
  });

  describe('by amount', () => {
    const total = cartState.total;
    beforeEach(() => { cartState.total = () => 3.5; });
    afterEach(() => { cartState.total = total; });

    function confirmAmounts(...amounts: string[]) {
      render(<SplitBillScreen />);
      fireEvent.click(screen.getByText('By amount'));
      screen.getAllByRole('spinbutton').forEach((input, i) =>
        fireEvent.change(input, { target: { value: amounts[i] } }));
      fireEvent.click(screen.getByText('Confirm Split'));
    }

    it('saves one order and takes $2.00 and $1.50 on its payment screen', async () => {
      confirmAmounts('2.00', '1.50');

      await waitFor(() => expect(navigate).toHaveBeenCalledWith('/payment/300', {
        state: { amountParts: ['2.00', '1.50'] },
      }));
      expect(createOrder).toHaveBeenCalledOnce();
      expect(splitOrder).not.toHaveBeenCalled();
      expect(cartState.newOrder).toHaveBeenCalledOnce();
    });

    it('saves the changes of an order the server already has instead of a second order', async () => {
      routeParams.orderId = '300';
      cartState.serverOrderId = 300;
      persist.mockResolvedValue(undefined);
      const detail = await getOrderDetail();
      getOrderDetail.mockResolvedValue({ order: { ...detail.order, total: 3.5 } });
      confirmAmounts('2.00', '1.50');

      await waitFor(() => expect(navigate).toHaveBeenCalledWith('/payment/300', expect.anything()));
      expect(persist).toHaveBeenCalledOnce();
      expect(createOrder).not.toHaveBeenCalled();
    });

    it('keeps the cart when the order could not be saved', async () => {
      createOrder.mockRejectedValue(new TypeError('Failed to fetch'));
      confirmAmounts('2.00', '1.50');

      await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
      expect(cartState.newOrder).not.toHaveBeenCalled();
      expect(navigate).not.toHaveBeenCalled();
    });
  });

  it.each(['close', 'drawer', 'PIN', 'account', 'denied'])('stops the split after %s while reading items', async change => {
    const detail = await getOrderDetail();
    getOrderDetail.mockClear();
    getOrderDetail.mockImplementationOnce(async () => {
      if (change === 'close') useSessionCloseQueueStore.getState().enqueue({ sessionId: 9, closingFloat: 5 });
      if (change === 'drawer') openTradeDrawer(10, '7', 7);
      if (change === 'PIN') openTradeDrawer(9, '8', 7);
      if (change === 'account') openTradeDrawer(9, '7', 7, 'another-token', 202);
      if (change === 'denied') getCurrentSession.mockRejectedValueOnce(Object.assign(new Error('Denied'), { statusCode: 403 }));
      return detail;
    });
    confirm();
    await waitFor(() => expect(getOrderDetail).toHaveBeenCalledOnce());
    expect(splitOrder).not.toHaveBeenCalled();
    expect(cartState.setServerOrderId).toHaveBeenCalledWith(300);
    expect(cartState.newOrder).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
  });

  it('keeps the acknowledged order through online rediscovery during create', async () => {
    let resolve!: () => void;
    createOrder.mockImplementationOnce(() => new Promise(done => {
      resolve = () => done({ orderId: '300' });
    }));
    confirm();
    await waitFor(() => expect(createOrder).toHaveBeenCalledOnce());
    await act(async () => {
      await discoverRegister(() => true);
      resolve();
    });
    expect(cartState.setServerOrderId).toHaveBeenCalledWith(300);
    expect(splitOrder).toHaveBeenCalledOnce();
    expect(cartState.newOrder).toHaveBeenCalledOnce();
  });

  it('keeps a confirmed order id after detail timeout and never continues on late items', async () => {
    vi.useFakeTimers();
    const detail = await getOrderDetail();
    getOrderDetail.mockClear();
    let release!: () => void;
    getOrderDetail.mockImplementationOnce(() => new Promise(done => { release = () => done(detail); }));
    confirm();
    await act(async () => { await vi.advanceTimersByTimeAsync(61000); });
    expect(cartState.serverOrderId).toBe(300);
    expect(toastMock.error).toHaveBeenCalledOnce();
    await act(async () => { release(); });
    expect(splitOrder).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
  });

  it.each([true, false])('rejects a foreign saved ticket before split or resume with server lines %s', async synced => {
    routeParams.orderId = '300';
    cartState.serverOrderId = 300;
    if (synced) cartState.items = cartState.items.map((item, i) => ({ ...item, id: String(i + 901) }));
    getOrderDetail.mockResolvedValueOnce({ order: { id: '300', sessionId: '8' } });
    confirm();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalledOnce());
    expect(persist).not.toHaveBeenCalled();
    expect(splitOrder).not.toHaveBeenCalled();
    expect(cartState.newOrder).not.toHaveBeenCalled();
  });
});
