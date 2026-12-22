import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import {
  useSessionCloseQueueStore,
  type QueuedSessionClose,
} from '../../shared/stores/sessionCloseQueueStore';
import { UnsendableEntryError } from '../../shared/utils/errorClassify';
import { noteCloseReceipt } from './closeCounts';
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

type SyncClose = (
  payload: SessionClosePayload,
  businessId?: string | null,
  entry?: QueuedSessionClose
) => Promise<void>;

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

export const syncCloseWithApi: SyncClose = async (payload, businessId, entry) => {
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
  const response = opts
    ? await sessionClient.closeSession(request, opts)
    : await sessionClient.closeSession(request);
  // After a switch to another business this close is still unsent in its own,
  // so it goes again there and the same counts come back.
  if (businessId && businessId !== getActiveDrainBusinessId()) return;
  // A timed-out request may finish after a retry or even after dismissal.
  if (entry) {
    const active = useSessionCloseQueueStore.getState().latest().find((item) => item.id === entry.id);
    if (active?.status !== 'syncing' || active.retries !== entry.retries + 1) return;
  }
  const by = {
    userId: entry?.userId,
    cashierName: entry?.cashierName,
    countedAt: entry?.queuedAt,
  };
  noteCloseReceipt(request, response, by, entry?.id);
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
  const { retry, markSynced, markFailed, markWaiting, latest } = useSessionCloseQueueStore.getState();
  return syncQueuedSessionCloses({
    entries,
    syncClose,
    retry,
    markSynced,
    markFailed,
    // A session closes once, so a second send never closes another one.
    keepWaiting: createRetryRule({ canSendTwice: () => true, markWaiting, gate: createServerGate() }),
    readEntry: (entryId) => latest().find((q) => q.id === entryId),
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
    return sendCloses(oldestFirst(pending.filter((entry) => !isHeld(entry) && !needsCashier(entry))), syncClose);
  });
}

/** Sends one close whatever still waits in its session: the caller has asked the cashier. */
export async function retrySessionClose(
  id: string,
  syncClose: SyncClose = syncCloseWithApi
): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  if (!activeBusinessId) return false;
  const entry = useSessionCloseQueueStore.getState().latest().find((item) => item.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;

  const result = await sendCloses([entry], syncClose);
  return result.synced === 1;
}
