import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import {
  useSessionCloseQueueStore,
  type QueuedSessionClose,
} from '../../shared/stores/sessionCloseQueueStore';
import { UnsendableEntryError } from '../../shared/utils/errorClassify';
import { closeSessionRequest, type SessionClosePayload } from './closeSessionWorkflow';
import { syncQueuedSessionCloses } from './syncSessionCloseQueue';
import { runExclusiveDrain } from '../offline-queue/drainGuard';
import { oldestFirst } from '../offline-queue/queueOrder';
import { createRetryRule, createServerGate } from '../offline-queue/retryRule';
import { countUnanswered, countWaiting } from '../offline-queue/sessionQueue';
import {
  entryMatchesActiveBusiness,
  getActiveDrainBusinessId,
} from '../offline-queue/queueBusinessGuard';

type SyncClose = (payload: SessionClosePayload, businessId?: string | null) => Promise<void>;

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

type RequestOptions = Parameters<typeof sessionClient.listSessions>[1];

/**
 * Whether the session is already closed with this count: an earlier send got
 * through and only its answer was lost. The server keeps the count in cents.
 */
async function isClosedWithCount(sessionId: number, counted: number, opts?: RequestOptions): Promise<boolean> {
  const { sessions } = await sessionClient.listSessions({}, opts);
  const session = sessions?.find((item) => Number(item.id) === sessionId);
  return session?.status === 'closed' && Math.abs((session.closingFloat ?? 0) - counted) < 0.006;
}

export const syncCloseWithApi: SyncClose = async (payload, businessId) => {
  // Never resolve and close whatever session happens to be open when a queued
  // close lacks its originating session id.
  if (
    payload.sessionId == null ||
    !Number.isInteger(payload.sessionId) ||
    payload.sessionId <= 0
  ) {
    throw new UnsendableEntryError('Queued session close is missing its originating register session ID.');
  }
  const sessionId = payload.sessionId;
  const opts = businessId ? { headers: { [BUSINESS_ID_HEADER]: businessId } } : undefined;
  const request = closeSessionRequest(sessionId, payload);
  try {
    if (opts) {
      await sessionClient.closeSession(request, opts);
    } else {
      await sessionClient.closeSession(request);
    }
  } catch (error) {
    const notOpen = error instanceof Error && 'statusCode' in error && error.statusCode === 404;
    if (!notOpen || !(await isClosedWithCount(sessionId, payload.closingFloat, opts))) throw error;
  }
};

/** A close goes after every sale and cash entry of its session that can still be sent. */
function isHeld({ payload }: QueuedSessionClose): boolean {
  return payload.sessionId != null && countWaiting(payload.sessionId) > 0;
}

/** Only its own button sends a close past a sale that got no answer. */
function needsCashier({ payload }: QueuedSessionClose): boolean {
  return payload.sessionId != null && countUnanswered(payload.sessionId) > 0;
}

function sendCloses(entries: QueuedSessionClose[], syncClose: SyncClose) {
  const { retry, markSynced, markFailed, markWaiting } = useSessionCloseQueueStore.getState();
  return syncQueuedSessionCloses({
    entries: entries.filter((entry) => !isHeld(entry)),
    syncClose,
    retry,
    markSynced,
    markFailed,
    // A session closes once, so a second send never closes another one.
    keepWaiting: createRetryRule({ canSendTwice: () => true, markWaiting, gate: createServerGate() }),
    readEntry: (entryId) => useSessionCloseQueueStore.getState().queue.find((q) => q.id === entryId),
  });
}

export async function syncPendingSessionCloses(
  syncClose: SyncClose = syncCloseWithApi
): Promise<{ attempted: number; synced: number; failed: number }> {
  return runExclusiveDrain('session-closes', () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return Promise.resolve({ attempted: 0, synced: 0, failed: 0 });
    }
    // Recover entries stranded in 'syncing' by a crash before filtering.
    useSessionCloseQueueStore.getState().requeueStalled();
    const pending = useSessionCloseQueueStore
      .getState()
      .queue.filter(
        (entry) =>
          entry.status === 'pending' && entryMatchesActiveBusiness(entry.businessId, activeBusinessId)
      );
    return sendCloses(oldestFirst(pending.filter((entry) => !needsCashier(entry))), syncClose);
  });
}

export async function retrySessionClose(
  id: string,
  syncClose: SyncClose = syncCloseWithApi
): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  if (!activeBusinessId) return false;
  const entry = useSessionCloseQueueStore.getState().queue.find((item) => item.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;

  const result = await sendCloses([entry], syncClose);
  return result.synced === 1;
}
