import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRegisterSlipStore } from '../../shared/stores/registerSlipStore';

const sendWaiting = vi.hoisted(() => vi.fn());
vi.mock('./sendQueues', () => ({ sendWaiting }));
vi.mock('./sessionQueue', () => ({ hasWaiting: () => false }));

import { startResending, type ResendTimer } from './resendTimer';

const pass = (slipsWaiting: boolean) => ({
  attempted: 0,
  synced: 0,
  failed: 0,
  photosWaiting: false,
  slipsWaiting,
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
});
