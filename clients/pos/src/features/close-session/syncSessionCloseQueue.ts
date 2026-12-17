import type { SessionClosePayload } from './closeSessionWorkflow';
import type { QueuedSessionClose } from '../../shared/stores/sessionCloseQueueStore';
import { getOneKitErrorMessage } from '@voxire/api';
import type { KeepWaiting } from '../offline-queue/retryRule';
import { withinLimit } from '../offline-queue/sendLimit';
import { hasTurn } from '../offline-queue/tabTurn';

interface SyncQueuedSessionClosesParams {
  entries: QueuedSessionClose[];
  syncClose: (payload: SessionClosePayload, businessId?: string | null, entry?: QueuedSessionClose) => Promise<void>;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string) => void;
  /** Without it every failure is final. */
  keepWaiting?: KeepWaiting<QueuedSessionClose>;
  /** Fresh store read so claims are checked against live state, not a
   *  snapshot that may already have been claimed by another runner. */
  readEntry?: (id: string) => QueuedSessionClose | undefined;
}

interface SyncQueuedSessionClosesResult {
  attempted: number;
  synced: number;
  failed: number;
}

export async function syncQueuedSessionCloses({
  entries,
  syncClose,
  retry,
  markSynced,
  markFailed,
  keepWaiting,
  readEntry,
}: SyncQueuedSessionClosesParams): Promise<SyncQueuedSessionClosesResult> {
  const result: SyncQueuedSessionClosesResult = { attempted: 0, synced: 0, failed: 0 };

  for (const entry of entries) {
    const current = readEntry ? readEntry(entry.id) : entry;
    if (!current || current.status === 'syncing') continue;
    if (!hasTurn()) break;

    result.attempted += 1;
    retry(current.id);

    try {
      await withinLimit(syncClose(current.payload, current.businessId, current));
      markSynced(current.id);
      result.synced += 1;
    } catch (error) {
      const message = getOneKitErrorMessage(error, 'Sync failed');
      if (!(await keepWaiting?.(current, error, message))) markFailed(current.id, message);
      result.failed += 1;
    }
  }

  return result;
}
