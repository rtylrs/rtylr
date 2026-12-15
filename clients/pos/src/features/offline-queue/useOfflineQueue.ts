import { useCallback } from 'react';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { syncQueuedOrders } from './syncOfflineQueue';
import { replayQueuedOrder } from './offlineQueueSync';
import {
  retrySessionClose,
  syncAllSessionCloses,
} from '../close-session/sessionCloseQueueSync';
import { retryCashMovement, syncAllCashMovements } from '../cash-drop/cashMovementQueueSync';
import { entryMatchesActiveBusiness, getActiveDrainBusinessId } from './queueBusinessGuard';
import { forgetUnrecordedReceiptPhotos } from '../register/receipt/receiptPhotoQueue';

export function useOfflineQueue() {
  const store = useOfflineQueueStore();
  const sessionCloseStore = useSessionCloseQueueStore();
  const cashMovementStore = useCashMovementQueueStore();

  const flush = useCallback(async () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return { attempted: 0, synced: 0, failed: 0 };
    }
    const ordersResult = await (async () => {
      const { retry, markSynced, markFailed } = useOfflineQueueStore.getState();
      const entries = useOfflineQueueStore
        .getState()
        .queue.filter((entry) => entryMatchesActiveBusiness(entry.businessId, activeBusinessId));
      return syncQueuedOrders({
        entries,
        syncOrder: replayQueuedOrder,
        retry,
        markSynced,
        markFailed,
        readEntry: (id) => useOfflineQueueStore.getState().queue.find((q) => q.id === id),
      });
    })();
    const sessionResult = await syncAllSessionCloses();
    const cashResult = await syncAllCashMovements();
    return {
      attempted: ordersResult.attempted + sessionResult.attempted + cashResult.attempted,
      synced: ordersResult.synced + sessionResult.synced + cashResult.synced,
      failed: ordersResult.failed + sessionResult.failed + cashResult.failed,
    };
  }, []);

  const retryOne = useCallback(async (id: string) => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) return false;
    const entry = useOfflineQueueStore.getState().queue.find((q) => q.id === id);
    if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;
    const { retry, markSynced, markFailed } = useOfflineQueueStore.getState();
    const result = await syncQueuedOrders({
      entries: [entry],
      syncOrder: replayQueuedOrder,
      retry,
      markSynced,
      markFailed,
    });
    return result.synced === 1;
  }, []);

  return {
    queue: store.queue,
    sessionCloseQueue: sessionCloseStore.queue,
    cashMovementQueue: cashMovementStore.queue,
    totalQueued: store.queue.length + sessionCloseStore.queue.length + cashMovementStore.queue.length,
    online: store.online,
    enqueue: store.enqueue,
    flush,
    retry: retryOne,
    retrySessionClose,
    retryCashMovement,
    // Discarding the orders discards the tenders and keys that would have
    // settled them, in the same write.
    clear: () => {
      // Photos kept for entries that never reached the server go with them.
      const discardedEntryIds = useCashMovementQueueStore.getState().queue.flatMap((item) =>
        item.payload.client_entry_id ? [item.payload.client_entry_id] : []
      );
      store.clear();
      sessionCloseStore.clear();
      cashMovementStore.clear();
      void forgetUnrecordedReceiptPhotos(discardedEntryIds).catch(() => undefined);
    },
  };
}
