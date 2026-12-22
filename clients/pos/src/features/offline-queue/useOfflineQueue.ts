import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { countQueued } from './sessionQueue';
import { sendAll, sendOneClose, sendOneEntry, sendOneOrder } from './sendQueues';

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
    flush: async () => {
      const { synced } = await sendAll();
      const left = countQueued();
      return { synced, left };
    },
    retry: sendOneOrder,
    retrySessionClose: sendOneClose,
    retryCashMovement: sendOneEntry,
    // Cash is queued after a send attempt. Even zero retries can mean a lost reply.
    clear: () => {
      store.clear();
      sessionCloseStore.clear();
    },
  };
}
