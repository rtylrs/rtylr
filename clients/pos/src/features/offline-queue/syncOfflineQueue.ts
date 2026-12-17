import type { OfflineQueuedOrder } from '../../shared/types/pos';
import { getOneKitErrorMessage } from '@voxire/api';
import type { KeepWaiting } from './retryRule';
import { withinLimit } from './sendLimit';

/** Replays one entry. Rejecting leaves the entry queued, never marks it synced. */
export type SyncOrder = (entry: OfflineQueuedOrder) => Promise<void>;

interface SyncQueuedOrdersParams {
  entries: OfflineQueuedOrder[];
  syncOrder: SyncOrder;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, err: string) => void;
  /** Without it every failure is final. */
  keepWaiting?: KeepWaiting<OfflineQueuedOrder>;
  /** Fresh store read so claims are checked against live state, not a
   *  snapshot that may already have been claimed by another runner. */
  readEntry?: (id: string) => OfflineQueuedOrder | undefined;
}

interface SyncQueuedOrdersResult {
  attempted: number;
  synced: number;
  failed: number;
}

export async function syncQueuedOrders({
  entries,
  syncOrder,
  retry,
  markSynced,
  markFailed,
  keepWaiting,
  readEntry,
}: SyncQueuedOrdersParams): Promise<SyncQueuedOrdersResult> {
  const result: SyncQueuedOrdersResult = { attempted: 0, synced: 0, failed: 0 };

  for (const entry of entries) {
    const current = readEntry ? readEntry(entry.id) : entry;
    if (!current || current.status === 'syncing') continue;

    result.attempted += 1;
    retry(current.id);

    try {
      await withinLimit(syncOrder(current));
      markSynced(current.id);
      result.synced += 1;
    } catch (error) {
      const message = getOneKitErrorMessage(error, 'Sync failed');
      // Read again: the server may have given the order its id before it failed.
      const kept = await keepWaiting?.(readEntry?.(current.id) ?? current, error, message);
      if (!kept) markFailed(current.id, message);
      result.failed += 1;
    }
  }

  return result;
}
