import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { syncPendingOfflineOrders } from './offlineQueueSync';

const api = vi.hoisted(() => ({
  createOrder: vi.fn(),
  processPayment: vi.fn(),
}));

vi.mock('@voxire/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@voxire/api')>();
  return {
    ...actual,
    createOneKitClient: () => ({ createOrder: api.createOrder, processPayment: api.processPayment }),
  };
});

const payload: CreateOrderRequest = {
  sessionId: '0',
  tableId: '0',
  locationId: '0',
  type: '',
  customerId: '0',
  customerName: '',
  paymentMethod: 'cash',
  notes: '',
  kitchenNotes: '',
  items: [{ unitPrice: 900_000, quantity: 1, discountPct: 0, taxRate: 0 }],
};

beforeEach(() => {
  clearTestBusinessToken();
  setTestBusinessToken(101);
  useOfflineQueueStore.setState({ queue: [], online: true });
  api.createOrder.mockReset();
  api.processPayment.mockReset();
  api.createOrder.mockResolvedValue({ orderId: '501' });
  api.processPayment.mockResolvedValue({ message: 'Payment processed' });
});

afterEach(() => {
  clearTestBusinessToken();
});

describe('a queued sale taken in more than one currency', () => {
  it('replays its cash lines at the rates the till had', async () => {
    useOfflineQueueStore.getState().enqueue(payload, {
      idempotencyKey: 'sale-key-1',
      tender: {
        paymentMethod: 'cash',
        amountPaid: 900_000,
        localOrderId: 'local-1',
        cashTendered: [{ currency: 'USD', amount: 20 }],
        changeGiven: [{ currency: 'USD', amount: 10 }],
        orderExchangeRate: '90000',
      },
    });

    expect(await syncPendingOfflineOrders()).toEqual({ attempted: 1, synced: 1, failed: 0 });
    expect(api.processPayment).toHaveBeenCalledWith(
      {
        orderId: '501',
        paymentMethod: 'cash',
        amountPaid: 900_000,
        cashTendered: [{ currency: 'USD', amount: 20 }],
        changeGiven: [{ currency: 'USD', amount: 10 }],
        orderExchangeRate: '90000',
      },
      { headers: expect.objectContaining({ 'Idempotency-Key': 'sale-key-1' }) }
    );
  });

  it('sends no cash lines for a sale in the drawer currency alone', async () => {
    useOfflineQueueStore.getState().enqueue(payload, {
      idempotencyKey: 'sale-key-2',
      tender: { paymentMethod: 'cash', amountPaid: 900_000, localOrderId: 'local-2' },
    });

    await syncPendingOfflineOrders();
    const sent = api.processPayment.mock.calls[0]?.[0] as Record<string, unknown>;
    expect(sent).toEqual({ orderId: '501', paymentMethod: 'cash', amountPaid: 900_000 });
  });
});
