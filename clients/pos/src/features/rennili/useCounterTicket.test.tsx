import { renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const openOrderTicket = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ openOrderTicket }),
}));

import { useCounterTicket } from './useCounterTicket';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';

const apiError = (statusCode: number, code: string) =>
  Object.assign(new Error(code), { statusCode, code });

beforeEach(() => {
  openOrderTicket.mockReset();
  useOfflineQueueStore.setState({ online: true });
});

describe('useCounterTicket', () => {
  it('returns the Rennili URL once the ticket opens', async () => {
    openOrderTicket.mockResolvedValue({ publicToken: 'tok-hook' });

    const { result } = renderHook(() => useCounterTicket('201'));

    expect(result.current).toBeNull();
    await waitFor(() => expect(result.current).toBe('https://rennili.rtylr.com/t/tok-hook'));
  });

  it.each([
    ['counter_orders_off', '202', () => openOrderTicket.mockRejectedValue(apiError(409, 'counter_orders_off'))],
    ['forbidden', '203', () => openOrderTicket.mockRejectedValue(apiError(403, 'forbidden'))],
  ])('stays empty on %s', async (_reason, orderId, arrange) => {
    arrange();

    const { result } = renderHook(() => useCounterTicket(orderId));

    await waitFor(() => expect(openOrderTicket).toHaveBeenCalledTimes(1));
    await Promise.resolve();
    expect(result.current).toBeNull();
  });

  it('stays empty and sends nothing while offline', async () => {
    useOfflineQueueStore.setState({ online: false });

    const { result } = renderHook(() => useCounterTicket('204'));

    await Promise.resolve();
    expect(result.current).toBeNull();
    expect(openOrderTicket).not.toHaveBeenCalled();
  });

  it('asks for nothing when the order gets no QR', () => {
    const { result } = renderHook(() => useCounterTicket(undefined));

    expect(result.current).toBeNull();
    expect(openOrderTicket).not.toHaveBeenCalled();
  });
});
