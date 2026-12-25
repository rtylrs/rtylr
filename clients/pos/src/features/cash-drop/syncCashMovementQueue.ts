import {
  canSendTwice,
  type CashMovementPayload,
  type QueuedCashMovement,
  type QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { getOneKitErrorMessage } from '@voxire/api';
import { isRetryableTransportError, isSignedOutError, refusalCode } from '../../shared/utils/errorClassify';
import type { KeepWaiting, ServerGate } from '../offline-queue/retryRule';
import { withinLimit } from '../offline-queue/sendLimit';
import { hasTurn } from '../offline-queue/tabTurn';

interface SyncQueuedCashMovementsParams {
  entries: QueuedCashMovement[];
  syncMovement: (
    action: QueuedCashMovementAction,
    payload: CashMovementPayload,
    businessId?: string | null
  ) => Promise<void>;
  beforeRetry?: (entry: QueuedCashMovement) => boolean;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string, refusal?: string | null) => void;
  /** Without it every failure is final. */
  keepWaiting?: KeepWaiting<QueuedCashMovement>;
  /** Asked before each send. While the server does not answer, the rest stay as they are. */
  gate?: ServerGate;
  /** Fresh store read so claims are checked against live state, not a
   *  snapshot that may already have been claimed by another runner. */
  readEntry?: (id: string) => QueuedCashMovement | undefined;
}

interface SyncQueuedCashMovementsResult {
  attempted: number;
  synced: number;
  failed: number;
}

export async function syncQueuedCashMovements({
  entries,
  syncMovement,
  beforeRetry,
  retry,
  markSynced,
  markFailed,
  keepWaiting,
  gate,
  readEntry,
}: SyncQueuedCashMovementsParams): Promise<SyncQueuedCashMovementsResult> {
  const result: SyncQueuedCashMovementsResult = { attempted: 0, synced: 0, failed: 0 };

  for (const entry of entries) {
    const current = readEntry ? readEntry(entry.id) : entry;
    if (current !== entry || current.status === 'syncing' || !canSendTwice(current)) continue;

    if ((gate && !(await gate.isOpen())) || !hasTurn()) break;

    const unchanged = () => !readEntry || readEntry(current.id) === current;
    if (!unchanged() || (beforeRetry && (!beforeRetry(current) || !unchanged() || !hasTurn()))) continue;
    result.attempted += 1;
    retry(current.id);

    try {
      if (current.businessId) {
        await withinLimit(syncMovement(current.action, current.payload, current.businessId));
      } else {
        await withinLimit(syncMovement(current.action, current.payload));
      }
      markSynced(current.id);
      result.synced += 1;
    } catch (error) {
      const message = getOneKitErrorMessage(error, 'Sync failed');
      if (isRetryableTransportError(error) || isSignedOutError(error)) gate?.lost();
      if (!(await keepWaiting?.(current, error, message))) markFailed(current.id, message, refusalCode(error));
      result.failed += 1;
    }
  }

  return result;
}
