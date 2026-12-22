import { toast } from 'sonner';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const giftClient = vi.hoisted(() => ({ getGiftCardByCode: vi.fn(), redeemGiftCard: vi.fn() }));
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
    selector({ tipPresets: [0.2], features: { tips: settings.tips, tables: settings.tables } }),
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
  expect(getOrderDetail).toHaveBeenCalledOnce();
});

it.each([
  ['10', 2, 'Cash', false, false],
  ['0', 2, 'Cash', false, true],
  ['0', 2, 'Card', false, true],
  ['0', 3, 'Cash', false, false],
  ['0', 2.25, 'Cash', false, false],
  ['0', 2, 'Other', false, false],
  ['0', 2.25, 'Other', true, false],
] as const)(
  'guards session %s with a gift balance of %s alongside %s (other tender first: %s)',
  async (sessionId, currentBalance, tender, tenderFirst, allowed) => {
    getOrderDetail.mockResolvedValue({ order: order({ sessionId }) });
    giftClient.getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance, isActive: true } });
    giftClient.redeemGiftCard.mockImplementation(async () => { openTradeDrawer(11); });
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
    if (allowed) {
      await waitFor(() => expect(processPayment).toHaveBeenCalledOnce());
      expect(giftClient.redeemGiftCard).toHaveBeenCalledOnce();
      expect(processPayment.mock.calls[0][0].paymentMethod).toBe(tender.toLowerCase());
      for (const call of [giftClient.redeemGiftCard, processPayment]) {
        expect(call.mock.calls[0][1].headers['X-Business-Id']).toBe('101');
      }
      expect(addReceipt).not.toHaveBeenCalled();
      expect(navigate).not.toHaveBeenCalled();
    } else {
      await waitFor(() => expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/Gift card payment.*History/)));
      expect(giftClient.redeemGiftCard).not.toHaveBeenCalled();
      expect(processPayment).not.toHaveBeenCalled();
    }
    expect(getOrderDetail).toHaveBeenCalledOnce();
  }
);

it.each(['Cash', 'Card'])('blocks a tipped sessionless gift mix with %s before any debit', async tender => {
  settings.tips = true;
  getOrderDetail.mockResolvedValue({ order: order({ sessionId: '0', subtotal: 10, total: 10 }) });
  giftClient.getGiftCardByCode.mockResolvedValue({ giftCard: { code: 'GC-1', currentBalance: 1, isActive: true } });
  giftClient.redeemGiftCard.mockResolvedValue({});
  render(<MultiPayment />);
  fireEvent.click(await screen.findByRole('button', { name: /20%/ }));
  await addGiftTender();
  fireEvent.click(screen.getByRole('button', { name: tender }));
  expect(screen.getByPlaceholderText('11.00')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/Gift card payment.*History/)));
  expect(giftClient.redeemGiftCard).not.toHaveBeenCalled();
  expect(processPayment).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
});

it('leaves ordinary tipped checkout available', async () => {
  settings.tips = true;
  getOrderDetail.mockResolvedValue({ order: order({ sessionId: '0', subtotal: 10, total: 10 }) });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByRole('button', { name: /20%/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Card' }));
  fireEvent.click(screen.getByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(processPayment).toHaveBeenCalledOnce());
  expect(processPayment.mock.calls[0][0]).toMatchObject({ amountPaid: 12, paymentMethod: 'card' });
  expect(giftClient.redeemGiftCard).not.toHaveBeenCalled();
});

it('withholds checkout effects when another tab replaces a cart linked to a ticket', async () => {
  const { useCartStore } = await import('../../shared/stores/cartStore');
  const { setActiveLocationScope } = await import('../../shared/services/storage/posTenantStorage');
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
