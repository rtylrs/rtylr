import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const getOrderDetail = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const addReceipt = vi.hoisted(() => vi.fn());
const settings = vi.hoisted(() => ({ tables: true }));

const locationState = vi.hoisted(() => ({ state: null as unknown }));

vi.mock('@voxire/api', () => ({
  createOneKitClient: (client: { name?: string }) =>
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
    selector({ features: { tips: false, tables: settings.tables } }),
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
  settings.tables = true;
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
