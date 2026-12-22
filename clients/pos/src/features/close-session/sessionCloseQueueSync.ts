import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import {
  canSendClose,
  sameQueuedClose,
  useSessionCloseQueueStore,
  type QueuedSessionClose,
} from '../../shared/stores/sessionCloseQueueStore';
import { UnsendableEntryError } from '../../shared/utils/errorClassify';
import { receiptKind } from './closeCounts';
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
  if (
    !entry || !canSendClose(entry) || entry.businessId !== businessId ||
    JSON.stringify(payload) !== JSON.stringify(entry.payload) ||
    !useSessionCloseQueueStore.getState().latest().some((row) => sameQueuedClose(row, entry))
  ) throw new UnsendableEntryError('Queued close does not match the original register session.');

  const sent = structuredClone(entry);
  const request = closeSessionRequest(payload.sessionId, payload);
  const response = await sessionClient.closeSession(request, {
    headers: { [BUSINESS_ID_HEADER]: entry.scope.businessId },
  });
  const accepted = useSessionCloseQueueStore.getState().recordReceipt({
    id: sent.id,
    scope: sent.scope,
    kind: receiptKind(request, response),
    countedAt: sent.queuedAt,
  }, sent);
  if (!accepted) throw new UnsendableEntryError('Could not confirm the queued close on this till.');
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
  const original = new Map(entries.map((entry) => [entry.id, structuredClone(entry)]));
  const current = (id: string) => {
    const sent = original.get(id);
    return sent && latest().find((row) => sameQueuedClose(row, sent) && canSendClose(row));
  };
  return syncQueuedSessionCloses({
    entries,
    syncClose,
    retry,
    markSynced: (id) => { if (current(id)) markSynced(id); },
    markFailed: (id, message) => { if (current(id)) markFailed(id, message); },
    keepWaiting: createRetryRule({
      canSendTwice: () => true,
      markWaiting: (id, message, tries) => { if (current(id)) markWaiting(id, message, tries); },
      gate: createServerGate(),
    }),
    readEntry: current,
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
