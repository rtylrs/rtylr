import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import type { SessionClosePayload } from './closeSessionWorkflow';
import { syncQueuedSessionCloses } from './syncSessionCloseQueue';
import { runExclusiveDrain } from '../offline-queue/drainGuard';
import {
  entryMatchesActiveBusiness,
  getActiveDrainBusinessId,
} from '../offline-queue/queueBusinessGuard';

type SyncClose = (payload: SessionClosePayload, businessId?: string | null) => Promise<void>;

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

export const syncCloseWithApi: SyncClose = async (payload, businessId) => {
  // Never resolve and close whatever session happens to be open when a queued
  // close lacks its originating session id.
  if (
    payload.sessionId == null ||
    !Number.isInteger(payload.sessionId) ||
    payload.sessionId <= 0
  ) {
    throw new Error('Queued session close is missing its originating register session ID.');
  }
  const sessionId = payload.sessionId;
  const opts = businessId ? { headers: { [BUSINESS_ID_HEADER]: businessId } } : undefined;
  if (opts) {
    await sessionClient.closeSession(
      { id: String(sessionId), closingFloat: payload.closingFloat },
      opts
    );
  } else {
    await sessionClient.closeSession({ id: String(sessionId), closingFloat: payload.closingFloat });
  }
};

export async function syncPendingSessionCloses(
  syncClose: SyncClose = syncCloseWithApi
): Promise<{ attempted: number; synced: number; failed: number }> {
  return runExclusiveDrain('session-closes', () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return Promise.resolve({ attempted: 0, synced: 0, failed: 0 });
    }
    const store = useSessionCloseQueueStore.getState();
    // Recover entries stranded in 'syncing' by a crash before filtering.
    store.requeueStalled();
    const pending = useSessionCloseQueueStore
      .getState()
      .queue.filter(
        (entry) =>
          entry.status === 'pending' && entryMatchesActiveBusiness(entry.businessId, activeBusinessId)
      );

    return syncQueuedSessionCloses({
      entries: pending,
      syncClose,
      retry: store.retry,
      markSynced: store.markSynced,
      markFailed: store.markFailed,
      readEntry: (id) => useSessionCloseQueueStore.getState().queue.find((q) => q.id === id),
    });
  });
}

export async function syncAllSessionCloses(
  syncClose: SyncClose = syncCloseWithApi
): Promise<{ attempted: number; synced: number; failed: number }> {
  return runExclusiveDrain('session-closes', () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return Promise.resolve({ attempted: 0, synced: 0, failed: 0 });
    }
    const store = useSessionCloseQueueStore.getState();
    store.requeueStalled();
    const eligible = useSessionCloseQueueStore
      .getState()
      .queue.filter((entry) => entryMatchesActiveBusiness(entry.businessId, activeBusinessId));

    return syncQueuedSessionCloses({
      entries: eligible,
      syncClose,
      retry: store.retry,
      markSynced: store.markSynced,
      markFailed: store.markFailed,
      readEntry: (id) => useSessionCloseQueueStore.getState().queue.find((q) => q.id === id),
    });
  });
}

export async function retrySessionClose(
  id: string,
  syncClose: SyncClose = syncCloseWithApi
): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  if (!activeBusinessId) return false;
  const store = useSessionCloseQueueStore.getState();
  const entry = store.queue.find((item) => item.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;

  const result = await syncQueuedSessionCloses({
    entries: [entry],
    syncClose,
    retry: store.retry,
    markSynced: store.markSynced,
    markFailed: store.markFailed,
    readEntry: (entryId) => useSessionCloseQueueStore.getState().queue.find((q) => q.id === entryId),
  });

  return result.synced === 1;
}
