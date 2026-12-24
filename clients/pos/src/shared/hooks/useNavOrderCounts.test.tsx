import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import type { RealtimeEvent, RealtimeStatus } from '@voxire/api';
import { NAV_COUNTS_POLL_MS, useNavOrderCounts } from './useNavOrderCounts';
import { useNavOrderCountsStore } from '../stores/navOrderCountsStore';
import { useOfflineQueueStore } from '../stores/offlineQueueStore';
import { useUserStore } from '../stores/userStore';

const orderClient = vi.hoisted(() => ({ listOrders: vi.fn() }));
const realtime = vi.hoisted(() => ({
  handlers: [] as ((event: RealtimeEvent) => void)[],
  status: 'connected' as RealtimeStatus,
  subscribe: vi.fn(),
  subscribeStatus: vi.fn(),
}));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => orderClient,
  createApiClient: vi.fn(() => ({ defaults: {} })),
  safeFetch: vi.fn(() => ({})),
}));

vi.mock('../services/api/realtime', () => ({ posRealtime: realtime }));

let totals: Record<string, number>;

function emit(type: string): void {
  for (const handler of realtime.handlers) handler({ topic: 'business:42', type });
}

describe('useNavOrderCounts', () => {
  beforeEach(() => {
    totals = { pending: 1, confirmed: 0, preparing: 0, ready: 0 };
    orderClient.listOrders.mockReset();
    orderClient.listOrders.mockImplementation(async ({ status }: { status: string }) => ({
      orders: [],
      total: totals[status] ?? 0,
    }));
    realtime.handlers = [];
    realtime.status = 'connected';
    realtime.subscribe.mockReset();
    realtime.subscribe.mockImplementation(
      (_topic: string, handler: (event: RealtimeEvent) => void) => {
        realtime.handlers.push(handler);
        return () => {
          realtime.handlers = realtime.handlers.filter((h) => h !== handler);
        };
      },
    );
    realtime.subscribeStatus.mockReset();
    realtime.subscribeStatus.mockImplementation((handler: (status: RealtimeStatus) => void) => {
      handler(realtime.status);
      return () => {};
    });
    useNavOrderCountsStore.setState({ businessId: null, counts: null, fetchedAt: 0 });
    useOfflineQueueStore.setState({ online: true });
    useUserStore.setState({ businessId: '42' });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    useUserStore.setState({ businessId: null });
  });

  it('asks only for the totals of the counted statuses', async () => {
    const { result } = renderHook(() => useNavOrderCounts());

    await waitFor(() => expect(result.current?.orders.newCount).toBe(1));
    const statuses = orderClient.listOrders.mock.calls.map(([req]) => req.status).sort();
    expect(statuses).toEqual(['confirmed', 'pending', 'preparing', 'ready']);
    expect(orderClient.listOrders.mock.calls.every(([req]) => req.pageSize === 1)).toBe(true);
    expect(realtime.subscribe).toHaveBeenCalledWith('business:42', expect.any(Function));
  });

  it('refetches when a new order arrives over realtime', async () => {
    const { result } = renderHook(() => useNavOrderCounts());
    await waitFor(() => expect(result.current?.orders).toEqual({ newCount: 1, liveCount: 1 }));

    totals = { pending: 2, confirmed: 1, preparing: 1, ready: 1 };
    act(() => emit('pos:order:created'));

    await waitFor(() => expect(result.current?.orders).toEqual({ newCount: 2, liveCount: 5 }));
    expect(result.current?.kds).toEqual({ newCount: 1, liveCount: 3 });
  });

  it('refetches when another terminal accepts an order', async () => {
    const { result } = renderHook(() => useNavOrderCounts());
    await waitFor(() => expect(result.current?.orders.newCount).toBe(1));

    totals = { pending: 0, confirmed: 1, preparing: 0, ready: 0 };
    act(() => emit('pos:order:updated'));

    await waitFor(() => expect(result.current?.kds).toEqual({ newCount: 1, liveCount: 1 }));
    expect(result.current?.orders).toEqual({ newCount: 0, liveCount: 1 });
  });

  it('ignores events that cannot change the counts', async () => {
    const { result } = renderHook(() => useNavOrderCounts());
    await waitFor(() => expect(result.current).not.toBeNull());
    const callsAfterLoad = orderClient.listOrders.mock.calls.length;

    act(() => emit('pos:table:status'));
    await new Promise((resolve) => setTimeout(resolve, 400));

    expect(orderClient.listOrders.mock.calls.length).toBe(callsAfterLoad);
  });

  it('polls every 30 seconds while realtime is down', async () => {
    vi.useFakeTimers();
    realtime.status = 'reconnecting';
    const { result } = renderHook(() => useNavOrderCounts());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current?.orders.newCount).toBe(1);

    totals = { pending: 3, confirmed: 0, preparing: 0, ready: 0 };
    await act(async () => {
      await vi.advanceTimersByTimeAsync(NAV_COUNTS_POLL_MS);
    });

    expect(result.current?.orders.newCount).toBe(3);
  });

  it('shows nothing offline or before a business is known', async () => {
    useOfflineQueueStore.setState({ online: false });
    const offline = renderHook(() => useNavOrderCounts());
    expect(offline.result.current).toBeNull();
    offline.unmount();

    useOfflineQueueStore.setState({ online: true });
    useUserStore.setState({ businessId: null });
    const signedOut = renderHook(() => useNavOrderCounts());
    expect(signedOut.result.current).toBeNull();
    expect(orderClient.listOrders).not.toHaveBeenCalled();
  });

  it('hides the counts when the request fails instead of showing zero', async () => {
    orderClient.listOrders.mockRejectedValue(new Error('forbidden'));
    const { result } = renderHook(() => useNavOrderCounts());

    await waitFor(() => expect(orderClient.listOrders).toHaveBeenCalled());
    await waitFor(() => expect(useNavOrderCountsStore.getState().fetchedAt).toBeGreaterThan(0));
    expect(result.current).toBeNull();
  });
});
