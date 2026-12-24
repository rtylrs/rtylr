import { stagedCashBlocksClose } from '../../shared/stores/cashMovementQueueStore';
import {
  canSendClose,
  sameQueuedClose,
  useSessionCloseQueueStore,
  type QueuedSessionClose,
} from '../../shared/stores/sessionCloseQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { isRetryableTransportError, UnsendableEntryError } from '../../shared/utils/errorClassify';
import { receiptKind } from './closeCounts';
import { submitBoundClose } from './boundClose';
import {
  canRetryClose,
  closeIdentity,
  sameCloseOperator,
  subscribeCloseIdentity,
} from './closeIdentity';
import { hasTurn } from '../offline-queue/tabTurn';
import { pendingMoneyAtClose } from '../offline-queue/sendQueues';
import { withinLimit } from '../offline-queue/sendLimit';
import {
  closeSessionRequest,
  readCurrentSession,
  type SessionClosePayload,
} from './closeSessionWorkflow';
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

// The drain receives the row before claiming it. A later attempt may finish
// the same immutable submission, but a stale failure cannot release its claim.
function claimed(entry: QueuedSessionClose): boolean {
  return (
    entry.businessId === getActiveDrainBusinessId() &&
    useSessionCloseQueueStore
      .getState()
      .latest()
      .some(
        (row) =>
          row.status === 'syncing' &&
          row.retries === entry.retries + 1 &&
          sameQueuedClose(row, entry)
      )
  );
}

export const syncCloseWithApi: SyncClose = async (payload, businessId, entry) => {
  if (
    payload.sessionId == null ||
    !Number.isSafeInteger(payload.sessionId) ||
    payload.sessionId < 1
  ) {
    throw new UnsendableEntryError(
      'Queued session close is missing its originating register session ID.'
    );
  }
  if (
    !entry ||
    !canSendClose(entry) ||
    entry.businessId !== businessId ||
    JSON.stringify(payload) !== JSON.stringify(entry.payload) ||
    !claimed(entry)
  ) {
    throw new UnsendableEntryError('Queued close does not match the original register session.');
  }
  const sent = structuredClone(entry);
  const { scope } = sent;
  const request = closeSessionRequest(scope.sessionId, sent.payload);
  const store = useSessionCloseQueueStore.getState();
  const active = useRegisterSessionStore.getState().activeSession;
  const origin = closeIdentity();
  const stop = subscribeCloseIdentity();
  try {
    const money = pendingMoneyAtClose(scope.sessionId);
    // An unavailable current drawer can never authorize a first close.
    // The original closed snapshot is independently authorized on the server.
    const current = await withinLimit(readCurrentSession(), 20_000).catch(() => undefined);
    if (
      !hasTurn() ||
      !claimed(sent) ||
      !canSendClose(sent) ||
      origin !== closeIdentity() ||
      active !== useRegisterSessionStore.getState().activeSession ||
      money !== pendingMoneyAtClose(scope.sessionId)
    ) {
      if (claimed(sent)) store.requeueStalled(sent.id);
      throw new UnsendableEntryError('The original close attempt is no longer current.');
    }
    const verified =
      current?.id === scope.sessionId &&
      current.locationId === scope.locationId &&
      canRetryClose(scope);
    // A held posting permits only a replay after confirmed absence or a different drawer.
    const noLongerCurrent = current !== undefined && current?.id !== scope.sessionId;
    if (!noLongerCurrent && stagedCashBlocksClose(scope.businessId, scope.sessionId)) {
      throw new UnsendableEntryError('The original drawer has unresolved cash entries.');
    }
    const response = await submitBoundClose(
      request,
      scope,
      verified ? 'verified_current' : 'closed_only'
    );
    const accepted = store.recordReceipt(
      {
        id: sent.id,
        scope,
        kind: receiptKind(request, response),
        countedAt: sent.queuedAt,
      },
      sent
    );
    if (!accepted) {
      if (claimed(sent) && !sameCloseOperator(scope)) store.requeueStalled(sent.id);
      throw new UnsendableEntryError('Could not confirm the queued close on this till.');
    }
  } finally {
    stop();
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
  const { retry, markSynced, markFailed, markWaiting, latest } =
    useSessionCloseQueueStore.getState();
  const original = new Map(entries.map((entry) => [entry.id, structuredClone(entry)]));
  const current = (id: string) => {
    const sent = original.get(id);
    return (
      sent &&
      latest().find(
        (row) => row.retries === sent.retries && sameQueuedClose(row, sent) && canSendClose(row)
      )
    );
  };
  const belongsToAttempt = (id: string) => {
    const sent = original.get(id);
    return sent && claimed(sent);
  };
  const wait = createRetryRule<QueuedSessionClose>({
    canSendTwice: () => true,
    markWaiting: (id, message, tries) => {
      if (belongsToAttempt(id)) markWaiting(id, message, tries);
    },
    gate: createServerGate(),
  });
  return syncQueuedSessionCloses({
    entries,
    syncClose,
    retry,
    markSynced: (id) => {
      if (belongsToAttempt(id)) markSynced(id);
    },
    markFailed: (id, message) => {
      if (belongsToAttempt(id)) markFailed(id, message);
    },
    keepWaiting: async (entry, error, message) => {
      if (!claimed(entry)) return true;
      if (!canSendClose(entry) && isRetryableTransportError(error)) {
        useSessionCloseQueueStore.getState().requeueStalled(entry.id);
        return true;
      }
      return wait(entry, error, message);
    },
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
    // Only the original operator may recover an interrupted claim.
    const store = useSessionCloseQueueStore.getState();
    for (const entry of store.latest()) {
      if (entry.status === 'syncing' && canSendClose(entry)) store.requeueStalled(entry.id);
    }
    const pending = useSessionCloseQueueStore
      .getState()
      .queue.filter(
        (entry) =>
          entry.status === 'pending' &&
          entryMatchesActiveBusiness(entry.businessId, activeBusinessId)
      );
    return sendCloses(
      oldestFirst(pending.filter((entry) => !isHeld(entry) && !needsCashier(entry))),
      syncClose
    );
  });
}

/** Sends one close whatever still waits in its session: the caller has asked the cashier. */
export async function retrySessionClose(
  id: string,
  syncClose: SyncClose = syncCloseWithApi
): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  if (!activeBusinessId) return false;
  const entry = useSessionCloseQueueStore
    .getState()
    .latest()
    .find((item) => item.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;

  const result = await sendCloses([entry], syncClose);
  return result.synced === 1;
}
