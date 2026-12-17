import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { sendAll, sendOneClose, sendOneEntry, sendOneOrder } from './sendQueues';
import { forgetUnrecordedReceiptPhotos } from '../register/receipt/receiptPhotoQueue';

export function useOfflineQueue() {
  const store = useOfflineQueueStore();
  const sessionCloseStore = useSessionCloseQueueStore();
  const cashMovementStore = useCashMovementQueueStore();

  return {
    queue: store.queue,
    sessionCloseQueue: sessionCloseStore.queue,
    cashMovementQueue: cashMovementStore.queue,
    totalQueued: store.queue.length + sessionCloseStore.queue.length + cashMovementStore.queue.length,
    online: store.online,
    enqueue: store.enqueue,
    flush: sendAll,
    retry: sendOneOrder,
    retrySessionClose: async (id: string) => (await sendOneClose(id)).sent,
    retryCashMovement: sendOneEntry,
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
