import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useStockUseQueueStore } from '../../shared/stores/stockUseQueueStore';
import { countQueued } from './sessionQueue';
import { sendAll, sendOneClose, sendOneEntry, sendOneOrder, sendOneStockUse } from './sendQueues';

export function useOfflineQueue() {
  const store = useOfflineQueueStore();
  const sessionCloseStore = useSessionCloseQueueStore();
  const cashMovementStore = useCashMovementQueueStore();
  const stockUseQueue = useStockUseQueueStore((s) => s.queue);

  return {
    queue: store.queue,
    sessionCloseQueue: sessionCloseStore.queue,
    cashMovementQueue: cashMovementStore.queue,
    stockUseQueue,
    totalQueued:
      store.queue.length + sessionCloseStore.queue.length + cashMovementStore.queue.length + stockUseQueue.length,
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
    retryStockUse: sendOneStockUse,
    // Cash is queued after a send attempt. Even zero retries can mean a lost reply.
    clear: () => {
      const orders = store.latest();
      if (JSON.stringify(orders) !== JSON.stringify(store.queue)) return;
      // Keep any later changes and leave cash, receipt photos and closes in recovery.
      const reviewed = new Set(orders);
      useOfflineQueueStore.setState(state => ({ queue: state.queue.filter(row => !reviewed.has(row)) }));
    },
  };
}
