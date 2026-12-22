import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useCartStore } from '../../shared/stores/cartStore';
import { posLocationStorage, setActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const getOrderDetail = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastError = vi.hoisted(() => vi.fn());
const addReceipt = vi.hoisted(() => vi.fn());
const settings = vi.hoisted(() => ({ tables: true, tips: false }));
const getGiftCardByCode = vi.hoisted(() => vi.fn());
const settleGiftPayment = vi.hoisted(() => vi.fn());

const locationState = vi.hoisted(() => ({ state: null as unknown }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'OrderPaymentServiceClient' ? { processPayment } :
      client.name === 'GiftPaymentServiceClient' ? { settleGiftPayment } :
      client.name === 'GiftCardServiceClient' ? { getGiftCardByCode } : { getOrderDetail },
}));
vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
  useParams: () => ({ orderId: '700' }),
  useLocation: () => locationState,
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: toastError } }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ features: settings, tipPresets: [0, 0.1] }),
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

async function payInFull(): Promise<void> {
  render(<MultiPayment />);
  fireEvent.click(await screen.findByRole('button', { name: 'Add Payment' }));
  fireEvent.click(screen.getByRole('button', { name: /Finalize/ }));
  await waitFor(() => expect(navigate).toHaveBeenCalled());
}

beforeEach(() => {
  vi.clearAllMocks();
  setTestBusinessToken(88);
  settings.tables = true;
  settings.tips = false;
  processPayment.mockResolvedValue({ message: 'ok' });
});

afterEach(() => {
  cleanup();
  clearTestBusinessToken();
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

it('keeps a tip out of gift payments and a gift payment out of tips', async () => {
  settings.tips = true;
  getOrderDetail.mockResolvedValue({ order: order() });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByText('10%'));
  expect(screen.queryByText('Gift Card')).toBeNull();
  fireEvent.click(screen.getByText('0%'));
  fireEvent.click(screen.getByText('Gift Card'));
  expect(screen.queryByText('10%')).toBeNull();
});

it('replays a paid gift ticket after remount, even if the card is now empty', async () => {
  settings.tips = true;
  const code = 'GC-RETRY';
  getOrderDetail.mockResolvedValueOnce({ order: order() }).mockResolvedValueOnce({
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
    expect(screen.queryByText('10%')).toBeNull();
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
    if (step === 'load') setTestBusinessToken(88, 2);
    return { order: order() };
  });
  getGiftCardByCode.mockImplementation(async () => {
    if (step === 'verify') setTestBusinessToken(88, 2);
    return { giftCard: { code: 'GC-1', currentBalance: 5, isActive: true } };
  });
  render(<MultiPayment />);
  fireEvent.click(await screen.findByText('Gift Card'));
  fireEvent.change(screen.getByPlaceholderText(/Gift card code/), { target: { value: 'GC-1' } });
  fireEvent.click(screen.getByText('Verify'));
  if (step === 'finalize') {
    await screen.findByText(/Available balance/);
    fireEvent.click(screen.getByText('Add Payment'));
    setTestBusinessToken(88, 2);
    fireEvent.click(screen.getByText(/Finalize/));
  }
  await waitFor(() => expect(toastError).toHaveBeenCalled());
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
  useTerminalContextStore.getState().setTerminalContext(1, 2, '88');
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
    useTerminalContextStore.getState().clearTerminalContext();
    setActiveLocationScope(null);
  }
});
