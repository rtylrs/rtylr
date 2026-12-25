import { afterEach, describe, expect, it, vi } from 'vitest';
import { QueryClient } from '@tanstack/react-query';
import { HISTORY_REFRESH_DELAYS_MS, refreshHistoryLater } from './usePurchaseOrders';

describe('refreshing the purchase order history', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('fetches the history again across the worker minute, not once', () => {
    vi.useFakeTimers();
    const qc = new QueryClient();
    const invalidate = vi.spyOn(qc, 'invalidateQueries').mockResolvedValue();
    refreshHistoryLater(qc);

    expect(invalidate).not.toHaveBeenCalled();
    vi.advanceTimersByTime(3_000);
    expect(invalidate).toHaveBeenCalledTimes(1);
    expect(invalidate).toHaveBeenLastCalledWith({ queryKey: ['purchase-orders', 'history'] });
    vi.advanceTimersByTime(60_000);
    expect(invalidate).toHaveBeenCalledTimes(3);
    vi.advanceTimersByTime(15_000);
    expect(invalidate).toHaveBeenCalledTimes(HISTORY_REFRESH_DELAYS_MS.length);
    expect(Math.max(...HISTORY_REFRESH_DELAYS_MS)).toBeGreaterThan(60_000);
  });
});
