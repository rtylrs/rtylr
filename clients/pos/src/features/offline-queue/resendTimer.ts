import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useRegisterSlipStore } from '../../shared/stores/registerSlipStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useStockUseQueueStore } from '../../shared/stores/stockUseQueueStore';
import { sendWaiting } from './sendQueues';
import { hasWaiting } from './sessionQueue';

const GAPS_MS = [15_000, 30_000, 60_000, 120_000, 300_000];

const queues = [useOfflineQueueStore, useCashMovementQueueStore, useSessionCloseQueueStore, useStockUseQueueStore];

const queueLength = (): number => queues.reduce((sum, store) => sum + store.getState().queue.length, 0);

const slipCount = (): number => useRegisterSlipStore.getState().prints.length;

const discardCount = (): number => useStockUseQueueStore.getState().discards.length;

export interface ResendTimer {
  /** Sends now and starts again from the shortest gap. */
  sendNow: () => void;
  stop: () => void;
}

/**
 * Sends what waits, then again after growing gaps for as long as something
 * waits. A request can fail while the till still looks online, and then no
 * network event ever comes to send it again.
 */
export function startResending(): ResendTimer {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gap = 0;
  let sending = false;
  let stopped = false;
  let photosWaiting = false;
  let slipsWaiting = false;
  let discardsWaiting = false;
  let length = queueLength();
  let slips = slipCount();
  let discards = discardCount();

  const schedule = (): void => {
    if (stopped || sending || timer !== undefined) return;
    if (!(photosWaiting || slipsWaiting || discardsWaiting || hasWaiting())) return;
    timer = setTimeout(() => void send(), GAPS_MS[Math.min(gap, GAPS_MS.length - 1)]);
    gap += 1;
  };

  const cancel = (): void => {
    clearTimeout(timer);
    timer = undefined;
  };

  const send = async (): Promise<void> => {
    cancel();
    sending = true;
    const result = await sendWaiting();
    sending = false;
    photosWaiting = result.photosWaiting;
    slipsWaiting = result.slipsWaiting;
    discardsWaiting = result.discardsWaiting;
    if (result.synced > 0) gap = 0;
    schedule();
  };

  const unsubscribes = queues.map((store) =>
    store.subscribe(() => {
      const changed = queueLength() !== length;
      length = queueLength();
      if (changed && !sending) {
        gap = 0;
        cancel();
      }
      schedule();
    })
  );

  const startOver = (): void => {
    if (!sending) {
      gap = 0;
      cancel();
    }
    schedule();
  };

  // A slip print or a discard noted while online is sent at once; if that
  // fails, the timer keeps trying it like any other waiting write.
  unsubscribes.push(
    useRegisterSlipStore.subscribe(() => {
      const added = slipCount() > slips;
      slips = slipCount();
      if (!added) return;
      slipsWaiting = true;
      startOver();
    }),
    useStockUseQueueStore.subscribe(() => {
      const added = discardCount() > discards;
      discards = discardCount();
      if (!added) return;
      discardsWaiting = true;
      startOver();
    })
  );

  const sendNow = (): void => {
    gap = 0;
    if (!sending) void send();
  };

  sendNow();
  return {
    sendNow,
    stop: () => {
      stopped = true;
      cancel();
      unsubscribes.forEach((unsubscribe) => unsubscribe());
    },
  };
}
