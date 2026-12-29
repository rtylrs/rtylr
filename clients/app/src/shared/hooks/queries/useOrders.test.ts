import React from 'react';
import { act, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  get: vi.fn(),
  put: vi.fn(),
  detail: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => value,
}));

vi.mock('../../lib/clients', () => ({
  rest: { get: mocks.get, put: mocks.put },
  orderClient: { getOrderDetail: mocks.detail },
}));

vi.mock('i18next', () => ({ default: { t: (key: string) => key } }));

vi.mock('sonner', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

import { toast } from 'sonner';
import { useCancelOrder, useOrders } from './useOrders';

function createWrapper() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return ({ children }: { children: React.ReactNode }) =>
    React.createElement(QueryClientProvider, { client }, children);
}

describe('useOrders', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.get.mockResolvedValue({
      orders: [
        {
          id: '1',
          status: 'pending',
          subtotal: 10,
          total: 10,
          items: [{ id: 'i1', name: 'Coffee', quantity: 1, price: 10, total: 9 }],
        },
      ],
      total: 51,
      has_more: true,
      page: 1,
      page_size: 50,
    });
  });

  it('uses the registered dashboard list route and preserves its pagination metadata', async () => {
    mocks.get.mockResolvedValueOnce({
      orders: [
        {
          id: '1',
          status: 'pending',
          subtotal: 10,
          total: 10,
          items: [{ id: 'i1', name: 'Coffee', quantity: 1, price: 10, total: 9 }],
        },
      ],
      total: 51,
      has_more: true,
      page: 3,
      page_size: 25,
    });

    const { result } = renderHook(() => useOrders({ limit: 25, offset: 50, status: 'pending' }), {
      wrapper: createWrapper(),
    });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(mocks.get).toHaveBeenCalledWith('/pos/orders?page=3&page_size=25&status=pending');
    expect(result.current.data).toMatchObject({
      total: 51,
      hasMore: true,
      page: 3,
      pageSize: 25,
    });
    expect(result.current.data?.orders[0].items?.[0].total).toBe(9);
  });
});

/** What `unwrap` throws for an answer with this status. */
const refusal = (status: number) => ({ status, message: 'refused' });

describe('useCancelOrder', () => {
  const cancel = async () => {
    const { result } = renderHook(() => useCancelOrder(), { wrapper: createWrapper() });
    let outcome: unknown;
    await act(async () => {
      outcome = await result.current
        .mutateAsync({ id: '14', seenStatus: 'pending' })
        .catch(() => 'failed');
    });
    return outcome;
  };

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.detail.mockResolvedValue({ order: { id: '14', status: 'pending' } });
    mocks.put.mockResolvedValue({});
  });

  it('cancels an order that is still as the person saw it', async () => {
    expect(await cancel()).toMatchObject({ status: 'cancelled' });
    expect(mocks.detail).toHaveBeenCalledWith({ orderId: '14' });
    expect(mocks.put.mock.calls).toEqual([
      ['/pos/orders/v1/orders/14/status', { status: 'cancelled' }],
    ]);
    expect(toast.success).toHaveBeenCalledTimes(1);
  });

  it('leaves an order alone that moved on, and says so', async () => {
    mocks.detail.mockResolvedValue({
      order: { id: '14', status: 'served', paymentStatus: 'unpaid' },
    });
    expect(await cancel()).toEqual({ status: 'served', paymentStatus: 'unpaid' });
    expect(mocks.put).not.toHaveBeenCalled();
    expect(toast.success).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledTimes(1);
  });

  it('sends nothing when someone else cancelled the order already', async () => {
    mocks.detail.mockResolvedValue({ order: { id: '14', status: 'cancelled' } });
    expect(await cancel()).toMatchObject({ status: 'cancelled' });
    expect(mocks.put).not.toHaveBeenCalled();
    expect(toast.error).not.toHaveBeenCalled();
  });

  it.each(['paid', 'partial'])(
    'sends nothing when the order is %s, and says to refund it first',
    async (paymentStatus) => {
      // Paid first and prepared afterwards: the status alone does not show it.
      mocks.detail.mockResolvedValue({ order: { id: '14', status: 'pending', paymentStatus } });
      expect(await cancel()).toEqual({ status: 'pending', paymentStatus });
      expect(mocks.put).not.toHaveBeenCalled();
      expect(vi.mocked(toast.error).mock.calls).toEqual([['orders.cancel.refundFirst']]);
    }
  );

  it('reads the order again when the server refuses, and says it was paid', async () => {
    mocks.detail
      .mockResolvedValueOnce({ order: { id: '14', status: 'pending', paymentStatus: 'unpaid' } })
      .mockResolvedValueOnce({ order: { id: '14', status: 'paid', paymentStatus: 'paid' } });
    mocks.put.mockRejectedValue(refusal(409));
    expect(await cancel()).toEqual({ status: 'paid', paymentStatus: 'paid' });
    expect(mocks.put).toHaveBeenCalledTimes(1);
    expect(vi.mocked(toast.error).mock.calls).toEqual([['orders.cancel.refundFirst']]);
    expect(toast.success).not.toHaveBeenCalled();
  });

  it('says that the order was refunded meanwhile, not that it needs a refund', async () => {
    mocks.detail
      .mockResolvedValueOnce({ order: { id: '14', status: 'pending', paymentStatus: 'unpaid' } })
      .mockResolvedValueOnce({
        order: { id: '14', status: 'refunded', paymentStatus: 'refunded' },
      });
    mocks.put.mockRejectedValue(refusal(409));
    expect(await cancel()).toEqual({ status: 'refunded', paymentStatus: 'refunded' });
    expect(vi.mocked(toast.error).mock.calls).toEqual([['orders.cancel.movedOn']]);
  });

  it.each([409, 500])(
    'shows the usual error when a %d has nothing to do with a payment',
    async (code) => {
      mocks.put.mockRejectedValue(refusal(code));
      expect(await cancel()).toBe('failed');
      expect(vi.mocked(toast.error).mock.calls).toEqual([
        ['common.toasts.failedUpdateOrderStatus'],
      ]);
    }
  );

  it.each([
    ['cannot be read', () => mocks.detail.mockRejectedValue(new Error('no'))],
    ['comes without a status', () => mocks.detail.mockResolvedValue({ order: { id: '14' } })],
  ])('sends nothing and shows the error when the order %s', async (_case, arrange) => {
    arrange();
    expect(await cancel()).toBe('failed');
    expect(mocks.put).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledTimes(1);
  });
});
