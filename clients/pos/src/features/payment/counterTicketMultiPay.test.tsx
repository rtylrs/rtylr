import { toast } from 'sonner';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import React from 'react';
import { useCartStore } from '../../shared/stores/cartStore';
import { posLocationStorage, setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { setTestBusinessToken } from '../../test/tokenHelper';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const giftClient = vi.hoisted(() => ({ getGiftCardByCode: vi.fn(), redeemGiftCard: vi.fn() }));
const getGiftCardByCode = giftClient.getGiftCardByCode;
const settleGiftPayment = vi.hoisted(() => vi.fn());
const getOrderDetail = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const addReceipt = vi.hoisted(() => vi.fn());
const settings = vi.hoisted(() => ({ tables: true, tips: false }));

const locationState = vi.hoisted(() => ({ state: null as unknown }));

const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'SessionServiceClient' ? { getCurrentSession } :
    client.name === 'GiftCardServiceClient' ? giftClient :
    client.name === 'GiftPaymentServiceClient' ? { settleGiftPayment } :
    client.name === 'OrderPaymentServiceClient' ? { processPayment } : { getOrderDetail },
}));
vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
  useParams: () => ({ orderId: '700' }),
  useLocation: () => locationState,
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ tipPresets: [0, 0.1, 0.2], features: { tips: settings.tips, tables: settings.tables } }),
}));
vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: Record<string, unknown>) => unknown) => selector({ add: addReceipt }),
}));

import MultiPayment from './MultiPayment';

const order = (overrides: Record<string, unknown> = {}) => ({
  id: '700',
  orderNumber: 'ORD-20261202-0042',
  type: 'takeaway',
  tableId: '0',
  status: 'pending',
  subtotal: 4.5,
  taxAmount: 0,
  total: 4.5,
  items: [{ id: '1', name: 'Flat white', quantity: 1, unitPrice: 4.5, total: 4.5 }],
  ...overrides,
});

import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
});
afterEach(() => { cleanup(); resetTradeDrawer(); });

async function addGiftTender() {
  fireEvent.click(await screen.findByRole('button', { name: 'Gift Card' }));
  fireEvent.change(screen.getByPlaceholderText('Gift card code (GC-XXXX-XXXX)'), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText(/Available balance/);
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
}

async function payInFull(): Promise<void> {
  render(<MultiPayment />);
  fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(navigate).toHaveBeenCalled());
}

beforeEach(() => {
  vi.clearAllMocks();
  settings.tables = true;
  settings.tips = false;
  processPayment.mockResolvedValue({ message: 'ok' });
});

afterEach(() => {
  cleanup();
  locationState.state = null;
});

it('shows the order note and delivery address before payment', async () => {
  getOrderDetail.mockResolvedValue({
    order: order({ notes: 'Ring the bell\nDelivery address: 12 Hamra St\nDisplay currency: USD' }),
  });
  render(<MultiPayment />);

  const box = await screen.findByRole('note');
  expect(box.textContent).toBe('Order note: Ring the bellDelivery address: 12 Hamra St');
});

describe('Rennili after a multi-pay or split ticket payment', () => {
  it('ends a counter order on the order placed screen with its ticket', async () => {
    getOrderDetail.mockResolvedValue({ order: order() });
    await payInFull();

    expect(navigate).toHaveBeenCalledWith('/receipt');
    expect(addReceipt).toHaveBeenCalledTimes(1);
    expect(addReceipt.mock.calls[0][0]).toMatchObject({
      orderNumber: 'ORD-20261202-0042',
      counterTicketOrderId: '700',
      total: 4.5,
      payments: [expect.objectContaining({ method: 'cash', amount: 4.5 })],
    });
  });

  it('keeps a paid receipt although the order was loaded before it was paid', async () => {
    getOrderDetail.mockResolvedValue({ order: order({ paymentStatus: 'unpaid', amountPaid: 0 }) });
    await payInFull();

    expect(addReceipt.mock.calls[0][0]).toMatchObject({ paymentStatus: 'paid' });
  });

  it('treats a dine-in order without a table as self-service', async () => {
    getOrderDetail.mockResolvedValue({ order: order({ type: 'dine_in' }) });
    await payInFull();

    expect(navigate).toHaveBeenCalledWith('/receipt');
  });

  it.each([
    ['a table order', { type: 'dine_in', tableId: '4' }],
    ['a delivery order', { type: 'delivery' }],
  ])('sends %s back to receipt history with no ticket', async (_kind, overrides) => {
    getOrderDetail.mockResolvedValue({ order: order(overrides) });
    await payInFull();

    expect(navigate).toHaveBeenCalledWith('/receipts');
    expect(addReceipt).not.toHaveBeenCalled();
  });

  it('does not leave the screen when the charge fails', async () => {
    getOrderDetail.mockResolvedValue({ order: order() });
    processPayment.mockRejectedValue(new Error('declined'));
    render(<MultiPayment />);
    fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
    fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));

    await waitFor(() => expect(processPayment).toHaveBeenCalled());
    expect(navigate).not.toHaveBeenCalled();
    expect(addReceipt).not.toHaveBeenCalled();
  });

  it('advances directly to the next split ticket after paying ticket 1 of 2', async () => {
    locationState.state = { splitTickets: ['700', '701'], splitIndex: 0 };
    getOrderDetail.mockResolvedValue({ order: order() });

    render(<MultiPayment />);
    expect(await screen.findByText('Paying split ticket 1 of 2')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
    fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));

    await waitFor(() => {
      expect(navigate).toHaveBeenCalledWith('/payment/701', {
        replace: true,
        state: { splitTickets: ['700', '701'], splitIndex: 1 },
      });
    });
  });
});

it.each(['drawer', 'location', 'identity', 'closing'])('blocks a conflicting multi payment before posting (%s)', async change => {
  getOrderDetail.mockResolvedValue({ order: order({
    sessionId: change === 'drawer' ? '11' : '10',
    locationId: change === 'location' ? '2' : '1',
    id: change === 'identity' ? '701' : '700',
  }) });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
  if (change === 'closing') useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1 });
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(toast.error).toHaveBeenCalled());
  expect(processPayment).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
  // Once to open the screen; another drawer or location shows on the read before the charge.
  expect(getOrderDetail).toHaveBeenCalledTimes(['drawer', 'location'].includes(change) ? 2 : 1);
});

it('charges the order total by card although Tips is on', async () => {
  settings.tips = true;
  getOrderDetail.mockResolvedValue({ order: order({ sessionId: '0', subtotal: 10, total: 10 }) });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByRole('button', { name: 'Card' }));
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(processPayment).toHaveBeenCalledOnce());
  expect(processPayment.mock.calls[0][0]).toMatchObject({ amountPaid: 10, paymentMethod: 'card' });
  expect(giftClient.redeemGiftCard).not.toHaveBeenCalled();
});

it('withholds checkout effects when another tab replaces a cart linked to a ticket', async () => {
  setActiveLocationScope(1);
  useCartStore.getState().setServerOrderId(700);
  getOrderDetail.mockResolvedValue({ order: order({ sessionId: '10' }) });
  processPayment.mockImplementationOnce(async () => {
    localStorage.setItem('pos-active-cart:101:1', JSON.stringify({ state: { localOrderId: 'replacement' } }));
    return { message: 'ok' };
  });
  try {
    render(<MultiPayment />);
    fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
    fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
    await waitFor(() => expect(processPayment).toHaveBeenCalledOnce());
    await waitFor(() => expect(toast.error).toHaveBeenCalled());
    expect(addReceipt).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
  } finally {
    useCartStore.getState().newOrder();
    setActiveLocationScope(null);
  }
});

it('replays a paid gift ticket after remount, even if the card is now empty', async () => {
  settings.tips = true;
  const code = 'GC-RETRY';
  getOrderDetail.mockResolvedValueOnce({ order: order() }).mockResolvedValue({
    order: order({ status: 'paid', paymentStatus: 'paid' }),
  });
  const confirm = async (balance: number) => {
    getGiftCardByCode.mockResolvedValue({ giftCard: { code, currentBalance: balance, isActive: true } });
    render(<MultiPayment />);
    fireEvent.click(await screen.findByText('Gift Card'));
    fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: code } });
    fireEvent.click(screen.getByText('Verify'));
    await screen.findByText(/Available balance/);
    fireEvent.click(screen.getByText('Add Payment'));
    fireEvent.click(screen.getByText('Cash'));
    fireEvent.click(screen.getByText(/Finalize/));
  };
  settleGiftPayment.mockRejectedValueOnce(new TypeError('lost reply')).mockResolvedValueOnce({ orderId: '700', message: 'ok' });
  await confirm(4.5);
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(1));
  cleanup();
  await confirm(0);
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(2));
  expect(settleGiftPayment.mock.calls[1]).toEqual(settleGiftPayment.mock.calls[0]);
  expect(processPayment).not.toHaveBeenCalled();
  expect(addReceipt).toHaveBeenCalledTimes(1);
  expect(JSON.stringify(addReceipt.mock.calls[0])).not.toContain(code);
});

it.each(['load', 'verify', 'finalize'])('rejects a gift card after the account changes during %s', async (step) => {
  getOrderDetail.mockImplementationOnce(async () => {
    if (step === 'load') setTestBusinessToken(101, 2);
    return { order: order() };
  });
  getGiftCardByCode.mockImplementation(async () => {
    if (step === 'verify') setTestBusinessToken(101, 2);
    return { giftCard: { code: 'GC-1', currentBalance: 5, isActive: true } };
  });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByText('Gift Card'));
  fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  if (step === 'finalize') {
    await screen.findByText(/Available balance/);
    fireEvent.click(screen.getByText('Add Payment'));
    setTestBusinessToken(101, 2);
    fireEvent.click(screen.getByText(/Finalize/));
  }
  if (step !== 'finalize') await waitFor(() => expect(toast.error).toHaveBeenCalled());
  else await waitFor(() => expect(screen.getByRole('button', { name: /Finalize/ }).hasAttribute('disabled')).toBe(false));
  if (step === 'load') expect(getGiftCardByCode).not.toHaveBeenCalled();
  expect(settleGiftPayment).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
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

  getOrderDetail.mockResolvedValue({ order: order() });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByText('Gift Card'));
  const input = screen.getByPlaceholderText(/Gift card code/);

  fireEvent.change(input, { target: { value: 'gc-a' } });
  fireEvent.click(screen.getByText('Verify'));
  fireEvent.change(input, { target: { value: ' gc-b ' } });
  await act(async () => {
    finish?.();
    await pending;
  });

  fireEvent.click(screen.getByText('Add Payment'));
  expect(screen.queryByText(/GC-A/)).toBeNull();
  expect(settleGiftPayment).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText(/Available balance/);
  fireEvent.click(screen.getByText('Add Payment'));
  expect(screen.getByText(/Gift Card \(GC-B\)/)).toBeTruthy();
});

it.each(['Cash', 'Gift Card'])('does not add a zero %s row after gift covers the ticket', async (method) => {
  getOrderDetail.mockResolvedValue({ order: order() });
  getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: 10, isActive: true } });
  settleGiftPayment.mockResolvedValueOnce({ orderId: '700', message: 'ok' });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByText('Gift Card'));
  fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText(/Available balance/);
  fireEvent.click(screen.getByText('Add Payment'));
  if (method === 'Cash') fireEvent.click(screen.getByText('Cash'));
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '1' } });
  fireEvent.click(screen.getByText('Add Payment'));
  expect(screen.getAllByRole('button', { name: 'Remove' })).toHaveLength(1);
  fireEvent.click(screen.getByText(/Finalize/));
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(1));
  expect(settleGiftPayment.mock.calls[0][0].tenders).toEqual([{ method: 'gift_card', amountCents: '450', code: 'GC-1' }]);
});

it('does not navigate or create a receipt in another screen after a late gift reply', async () => {
  getOrderDetail.mockResolvedValue({ order: order() });
  getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: 10, isActive: true } });
  let finish: (() => void) | undefined;
  const response = new Promise<{ orderId: string }>((resolve) => {
    finish = () => resolve({ orderId: '700' });
  });
  settleGiftPayment.mockReturnValueOnce(response);
  render(<MultiPayment />);
  fireEvent.click(await screen.findByText('Gift Card'));
  fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  await screen.findByText(/Available balance/);
  fireEvent.click(screen.getByText('Add Payment'));
  fireEvent.click(screen.getByText(/Finalize/));
  await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(1));
  cleanup();
  await act(async () => {
    finish?.();
    await response;
  });
  expect(navigate).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
});

it('keeps a paid ticket settled without navigating over a new linked cart', async () => {
  setActiveLocationScope(1);
  useCartStore.getState().newOrder();
  useCartStore.getState().addItem({ productId: 1, name: 'Flat white', unitPrice: 4.5 });
  useCartStore.getState().setServerOrderId(700);
  try {
    getOrderDetail.mockResolvedValue({ order: order() });
    getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: 10, isActive: true } });
    settleGiftPayment.mockImplementationOnce(async () => {
      posLocationStorage?.setItem('pos-active-cart', { state: { localOrderId: 'another', items: [], serverOrderId: null } });
      return { orderId: '700' };
    });
    render(<MultiPayment />);
    fireEvent.click(await screen.findByText('Gift Card'));
    fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
    fireEvent.click(screen.getByText('Verify'));
    await screen.findByText(/Available balance/);
    fireEvent.click(screen.getByText('Add Payment'));
    fireEvent.click(screen.getByText(/Finalize/));
    await waitFor(() => expect(settleGiftPayment).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.getByRole('button', { name: /Finalize/ }).hasAttribute('disabled')).toBe(true));
    expect(navigate).not.toHaveBeenCalled();
    expect(addReceipt).not.toHaveBeenCalled();
  } finally {
    useCartStore.getState().clearCart();
    setActiveLocationScope(null);
  }
});

it('recovers an exact mixed payment from the prior drawer without advancing the split', async () => {
  const ticket = order({ sessionId: '10', locationId: '1', ownerId: '101' });
  getOrderDetail.mockResolvedValue({ order: ticket });
  giftClient.getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: 2, isActive: true } });
  settleGiftPayment.mockRejectedValueOnce(new TypeError('lost reply')).mockResolvedValueOnce({ orderId: '700' });
  locationState.state = { splitTickets: ['700', '701'], splitIndex: 0 };
  const attempt = async () => {
    render(<MultiPayment />);
    fireEvent.click(await screen.findByText('Gift Card'));
    fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
    fireEvent.click(screen.getByText('Verify'));
    await screen.findByText(/Available balance/);
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '2' } });
    fireEvent.click(screen.getByText('Add Payment'));
    fireEvent.click(screen.getByText('Cash'));
    fireEvent.click(screen.getByText('Add Payment'));
    fireEvent.click(screen.getByText(/Finalize/));
  };
  await attempt();
  await waitFor(() => expect(toast.error).toHaveBeenCalled());
  expect(settleGiftPayment).toHaveBeenCalledOnce();
  const [request, options] = settleGiftPayment.mock.calls[0];
  cleanup();
  openTradeDrawer(11);
  getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '11', locationId: '1' } });
  await attempt();
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith('Payment complete'));
  expect(getOrderDetail).toHaveBeenCalledTimes(4);
  expect(settleGiftPayment).toHaveBeenLastCalledWith({ ...request, replayOnly: true }, options);
  expect(localStorage.getItem('pos-drawer-movement:101:11')).toBeNull();
  expect(localStorage.getItem('pos-gift-payment:101:700')).toBeNull();
  expect(giftClient.redeemGiftCard).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
  expect(addReceipt).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
});

it.each([
  ['10', 2, 'Cash', false],
  ['0', 2, 'Cash', false],
  ['0', 2, 'Card', false],
  ['0', 3, 'Cash', false],
  ['0', 2.25, 'Cash', false],
  ['0', 2, 'Other', false],
  ['0', 2.25, 'Other', true],
] as const)('settles session %s with a gift balance of %s alongside %s atomically (other tender first: %s)',
  async (sessionId, currentBalance, tender, tenderFirst) => {
    getOrderDetail.mockResolvedValue({ order: order({ sessionId }) });
    giftClient.getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance, isActive: true } });
    settleGiftPayment.mockResolvedValueOnce({ orderId: '700' });
    render(<MultiPayment />);
    if (tenderFirst) {
      fireEvent.click(await screen.findByRole('button', { name: tender }));
      fireEvent.change(screen.getByRole('spinbutton'), { target: { value: String(4.5 - currentBalance) } });
      fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
    }
    await addGiftTender();
    if (!tenderFirst) {
      fireEvent.click(screen.getByRole('button', { name: tender }));
      fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
    }
    fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
    await waitFor(() => expect(addReceipt).toHaveBeenCalledOnce());
    const gift = { method: 'gift_card', code: 'GC-1', amountCents: String(currentBalance * 100) };
    const other = { method: tender.toLowerCase(), amountCents: String(450 - currentBalance * 100) };
    expect(settleGiftPayment).toHaveBeenCalledOnce();
    expect(settleGiftPayment).toHaveBeenCalledWith(
      { orderId: '700', tenders: tenderFirst ? [other, gift] : [gift, other] },
      { headers: { 'X-Business-Id': '101', 'Idempotency-Key': expect.any(String) } },
    );
    expect(giftClient.redeemGiftCard).not.toHaveBeenCalled();
    expect(processPayment).not.toHaveBeenCalled();
  }
);

/** The amounts the server accepts: `tender` in pos-orders/src/domain/settlement.rs. */
function serverTender(total: number, request: { paymentMethod: string; amountPaid: number; cashAmount: number }) {
  const { paymentMethod, amountPaid, cashAmount } = request;
  if (amountPaid < total) throw new Error('Amount paid is less than order total');
  if (cashAmount > total + 0.005) throw new Error('Cash part is more than the order total');
  if ((paymentMethod === 'cash' && cashAmount <= 0) || (paymentMethod !== 'cash' && cashAmount > total / 2 + 0.005)) {
    throw new Error('Cash part does not match the payment method');
  }
}

describe('a split payment with Tips on in a saved setting', () => {
  beforeEach(() => { settings.tips = true; });

  it('offers no tip', async () => {
    getOrderDetail.mockResolvedValue({ order: order() });
    render(<MultiPayment />);
    await screen.findByRole('button', { name: 'Add Payment' });
    expect(screen.queryByText('Tip')).toBeNull();
    expect(screen.queryByText('20%')).toBeNull();
  });

  it.each([
    ['dollars, all cash', 10, [['Cash', '6'], ['Cash', '4']], 'cash', 10],
    ['lira, all cash', 900_000, [['Cash', '540000'], ['Cash', '360000']], 'cash', 900_000],
    ['dinar, all cash', 7.5, [['Cash', '4.5'], ['Cash', '3']], 'cash', 7.5],
    ['dollars, cash and card', 10, [['Cash', '4.5'], ['Card', '5.5']], 'card', 4.5],
    ['lira, cash and card', 900_000, [['Cash', '500000'], ['Card', '400000']], 'cash', 500_000],
    ['dinar, cash and card', 7.5, [['Card', '5.25'], ['Cash', '2.25']], 'card', 2.25],
    ['parts that add up to 1.0499999999999998', 1.05, [['Cash', '0.36'], ['Cash', '0.69']], 'cash', 1.05],
  ] as const)('sends exactly the order total: %s', async (_name, total, tenders, paymentMethod, cashAmount) => {
    getOrderDetail.mockResolvedValue({ order: order({ sessionId: '0', subtotal: total, total }) });
    processPayment.mockImplementation(async (request) => {
      serverTender(total, request);
      return { message: 'ok' };
    });
    render(<MultiPayment />);
    await screen.findByRole('button', { name: 'Add Payment' });
    for (const [method, amount] of tenders) {
      fireEvent.click(screen.getByRole('button', { name: method }));
      fireEvent.change(screen.getByRole('spinbutton'), { target: { value: amount } });
      fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
    }
    fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));

    await waitFor(() => expect(navigate).toHaveBeenCalled());
    expect(toast.error).not.toHaveBeenCalled();
    expect(processPayment).toHaveBeenCalledOnce();
    expect(processPayment.mock.calls[0][0]).toMatchObject({ paymentMethod, amountPaid: total, cashAmount });
  });
});
