import { canSendTwice, cashSessionIds, useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { withoutDismissed } from '../../shared/stores/undoneEntries';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useStockUseQueueStore } from '../../shared/stores/stockUseQueueStore';
import { readsAsLostConnection } from '../../shared/utils/errorClassify';
import { entryMatchesActiveBusiness, getActiveDrainBusinessId } from './queueBusinessGuard';

type Status = 'pending' | 'syncing' | 'failed';

/** The register session of every queued sale and cash entry of the active business. */
function queuedMoney(): { sessions: Set<number>; status: Status; unanswered?: boolean; held?: boolean; unsettled?: boolean }[] {
  const businessId = getActiveDrainBusinessId();
  const orders = useOfflineQueueStore.getState().queue.map((entry) => ({
    ...entry,
    sessions: new Set([Number(entry.sessionId ?? entry.order.sessionId)]),
    unanswered: entry.unanswered ?? readsAsLostConnection(entry.lastError),
  }));
  const entries = withoutDismissed(useCashMovementQueueStore.getState().queue).map((entry) => ({
    ...entry,
    sessions: cashSessionIds(entry),
    held: !canSendTwice(entry),
    unsettled: !!entry.staged && entry.status === 'syncing',
  }));
  return [...orders, ...entries].filter((entry) => entryMatchesActiveBusiness(entry.businessId, businessId));
}

export function unresolvedLegacyCash(sessionId: number): number {
  return queuedMoney().filter((item) => item.held && item.sessions.has(sessionId)).length;
}

/** A legacy refusal does not prove that an earlier attempt failed. */
export function countWaiting(sessionId: number): number {
  return queuedMoney().filter((item) => item.sessions.has(sessionId) && (item.held || item.status !== 'failed')).length;
}

/**
 * Failed sales of a session that got no answer. The server may have them or
 * not, so the cashier decides; one it refused is not counted. A sale that
 * failed in an older version is told apart by its stored error.
 */
export function countUnanswered(sessionId: number): number {
  return queuedMoney().filter((item) => item.sessions.has(sessionId) && item.status === 'failed' && item.unanswered)
    .length;
}

/** Sales and cash entries of a session that the server does not have, refused ones included. */
export function countUnsent(sessionId: number): number {
  return queuedMoney().filter((item) => item.sessions.has(sessionId)).length;
}

/** Closes, and stock taken without a sale. The latter belongs to no register session. */
function queuedBesideMoney(): { status: Status }[] {
  const businessId = getActiveDrainBusinessId();
  return [...useSessionCloseQueueStore.getState().queue, ...useStockUseQueueStore.getState().queue].filter((entry) =>
    entryMatchesActiveBusiness(entry.businessId, businessId)
  );
}

/** Everything of the active business that is still on this till. */
export function countQueued(): number {
  return queuedMoney().length + queuedBesideMoney().length;
}

/**
 * Whether any sale or cash entry of the active business needs a pass: it waits
 * to be sent, or its first send was answered and its row could not go at once.
 * Such a row holds the close, and only a pass takes it away.
 */
export function hasWaitingMoney(): boolean {
  return queuedMoney().some((item) => item.status === 'pending' || item.unsettled);
}

/** Whether anything at all of the active business is waiting to be sent. */
export function hasWaiting(): boolean {
  return hasWaitingMoney() || queuedBesideMoney().some((entry) => entry.status === 'pending');
}
