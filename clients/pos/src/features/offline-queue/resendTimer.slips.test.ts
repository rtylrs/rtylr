import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRegisterSlipStore } from '../../shared/stores/registerSlipStore';
import { useStockUseQueueStore } from '../../shared/stores/stockUseQueueStore';

const sendWaiting = vi.hoisted(() => vi.fn());
vi.mock('./sendQueues', () => ({ sendWaiting }));
vi.mock('./sessionQueue', () => ({ hasWaiting: () => false }));

import { startResending, type ResendTimer } from './resendTimer';

const pass = (slipsWaiting: boolean, discardsWaiting = false) => ({
  attempted: 0,
  synced: 0,
  failed: 0,
  photosWaiting: false,
  slipsWaiting,
  discardsWaiting,
});

const print = (clientEntryId: string) => ({
  clientEntryId,
  businessId: '101',
  branchId: 4,
  printedAt: '2026-12-20T09:05:00.000Z',
  operatorToken: 'pin.token',
});

describe('resend timer and slip prints', () => {
  let timer: ResendTimer | null = null;

  beforeEach(() => {
    vi.useFakeTimers();
    useRegisterSlipStore.setState({ places: {}, printed: [], prints: [] });
  });

  afterEach(() => {
    timer?.stop();
    timer = null;
    vi.useRealTimers();
    sendWaiting.mockReset();
  });

  it('tries again while a slip print could not reach the server', async () => {
    sendWaiting.mockResolvedValueOnce(pass(true)).mockResolvedValue(pass(false));

    timer = startResending();
    await vi.advanceTimersByTimeAsync(0);
    expect(sendWaiting).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(15_000);
    expect(sendWaiting).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(600_000);
    expect(sendWaiting).toHaveBeenCalledTimes(2);
  });

  it('wakes up when a slip print is noted, and not when one is settled', async () => {
    sendWaiting.mockResolvedValue(pass(false));
    timer = startResending();
    await vi.advanceTimersByTimeAsync(0);
    expect(sendWaiting).toHaveBeenCalledTimes(1);

    useRegisterSlipStore.getState().notePrint(print('entry-0001'));
    await vi.advanceTimersByTimeAsync(15_000);
    expect(sendWaiting).toHaveBeenCalledTimes(2);

    useRegisterSlipStore.getState().settle('entry-0001');
    await vi.advanceTimersByTimeAsync(600_000);
    expect(sendWaiting).toHaveBeenCalledTimes(2);
  });

  it('wakes up for a discarded stock entry, and tries again while it could not be told', async () => {
    useStockUseQueueStore.setState({ queue: [], discards: [] });
    sendWaiting.mockResolvedValueOnce(pass(false)).mockResolvedValueOnce(pass(false, true)).mockResolvedValue(pass(false));
    timer = startResending();
    await vi.advanceTimersByTimeAsync(0);
    expect(sendWaiting).toHaveBeenCalledTimes(1);

    const entry = { operatorToken: null, request: { branchId: '4', productId: '31', quantity: 1 } };
    const discard = { id: 'entry-0001', businessId: '101', queuedAt: '2026-12-20T09:05:00.000Z', operatorToken: null };
    useStockUseQueueStore.setState({ discards: [{ ...discard, entry }] });
    await vi.advanceTimersByTimeAsync(15_000);
    expect(sendWaiting).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(sendWaiting).toHaveBeenCalledTimes(3);
    useStockUseQueueStore.setState({ discards: [] });
    await vi.advanceTimersByTimeAsync(600_000);
    expect(sendWaiting).toHaveBeenCalledTimes(3);
  });
});
