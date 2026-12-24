import type { OfflineQueuedOrder } from '../../shared/types/pos';
import { getOneKitErrorMessage } from '@voxire/api';
import { isRetryableTransportError, isSignedOutError } from '../../shared/utils/errorClassify';
import type { KeepWaiting, ServerGate } from './retryRule';
import { withinLimit } from './sendLimit';
import { hasTurn } from './tabTurn';

/** Replays one entry. Rejecting leaves the entry queued, never marks it synced. */
export type SyncOrder = (entry: OfflineQueuedOrder) => Promise<void>;

interface SyncQueuedOrdersParams {
  entries: OfflineQueuedOrder[];
  syncOrder: SyncOrder;
  beforeRetry?: (entry: OfflineQueuedOrder) => boolean;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, err: string, unanswered: boolean) => void;
  /** Without it every failure is final. */
  keepWaiting?: KeepWaiting<OfflineQueuedOrder>;
  /** Asked before each send. While the server does not answer, the rest stay as they are. Leave it out to send without asking. */
  gate?: ServerGate;
  /** Fresh store read so claims are checked against live state, not a
   *  snapshot that may already have been claimed by another runner. */
  readEntry?: (id: string) => OfflineQueuedOrder | undefined;
}

interface SyncQueuedOrdersResult {
  attempted: number;
  synced: number;
  failed: number;
  /** The server stopped answering, or another tab took the turn, before every entry was sent. */
  stopped?: boolean;
}

/**
 * A sale that gets no answer may exist on the server, so it cannot be sent
 * again by itself. The server is therefore asked before the first sale, and the
 * pass ends at the first one that fails that way: whatever it was would meet
 * the rest too, and they stay as they are.
 */
export async function syncQueuedOrders({
  entries,
  syncOrder,
  beforeRetry,
  retry,
  markSynced,
  markFailed,
  keepWaiting,
  gate,
  readEntry,
}: SyncQueuedOrdersParams): Promise<SyncQueuedOrdersResult> {
  const result: SyncQueuedOrdersResult = { attempted: 0, synced: 0, failed: 0 };

  for (const entry of entries) {
    const current = readEntry ? readEntry(entry.id) : entry;
    if (!current || current.status === 'syncing') continue;

    if ((gate && !(await gate.isOpen())) || !hasTurn()) {
      result.stopped = true;
      break;
    }

    if (beforeRetry) {
      const unchanged = () => !readEntry || JSON.stringify(readEntry(current.id)) === JSON.stringify(current);
      if (!unchanged() || !beforeRetry(current) || !unchanged() || !hasTurn()) continue;
    }
    result.attempted += 1;
    retry(current.id);

    try {
      await withinLimit(syncOrder(current));
      markSynced(current.id);
      result.synced += 1;
    } catch (error) {
      const message = getOneKitErrorMessage(error, 'Sync failed');
      const unanswered = isRetryableTransportError(error);
      if (unanswered || isSignedOutError(error)) gate?.lost();
      // Read again: the server may have given the order its id before it failed.
      const kept = await keepWaiting?.(readEntry?.(current.id) ?? current, error, message);
      result.failed += 1;
      if (kept) continue;
      markFailed(current.id, message, unanswered);
      if (unanswered) break;
    }
  }

  return result;
}
