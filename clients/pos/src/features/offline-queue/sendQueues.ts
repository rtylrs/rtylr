import { cashSessionIds, useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { canSendClose, sameQueuedClose, useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useStockUseQueueStore } from '../../shared/stores/stockUseQueueStore';
import { withoutDismissed } from '../../shared/stores/undoneEntries';
import { retryCashMovement, syncPendingCashMovements } from '../cash-drop/cashMovementQueueSync';
import { retrySessionClose, syncPendingSessionCloses } from '../close-session/sessionCloseQueueSync';
import { syncPendingReceiptPhotos } from '../register/receipt/receiptPhotoQueue';
import { syncPendingSlipPrints } from '../register/slip/slipPrintQueue';
import { syncPendingStockDiscards } from '../register/stock-use/stockDiscardSync';
import { retryStockUse, syncPendingStockUses } from '../register/stock-use/stockUseSync';
import { isDraining, runExclusiveDrain, runNextDrain } from './drainGuard';
import { retryOfflineOrder, syncPendingOfflineOrders } from './offlineQueueSync';
import { getActiveDrainBusinessId } from './queueBusinessGuard';
import { withinLimit } from './sendLimit';
import { hasTurn, inTurn } from './tabTurn';
import { countUnanswered, countWaiting, unresolvedLegacyCash } from './sessionQueue';

/**
 * Everything the till sends from its queues goes through here, one at a time
 * and always in this order: sales, cash entries, photos, slip prints, closes. The
 * server refuses an entry once its session is closed, so the close has to be last
 * of these. Waste, meals and stock used in service belong to no session: they go
 * after the closes, and never hold one back.
 */

const ALL_QUEUES = 'all-queues';

export interface SendResult {
  attempted: number;
  synced: number;
  failed: number;
}

interface PassResult extends SendResult {
  /** A photo is still waiting for a connection. */
  photosWaiting: boolean;
  /** A slip print is still waiting for a connection. */
  slipsWaiting: boolean;
  /** The History has not heard of a discarded stock entry for want of a connection. */
  discardsWaiting: boolean;
}

/** Runs `send` alone: no other send of this tab, and none of another one. */
export const alone = <T>(send: () => Promise<T>): Promise<T> => runNextDrain(ALL_QUEUES, () => inTurn(send));

// Direct close shares the same turn as the offline queues. Do not nest a drain inside it.
export const submitInCloseTurn = <T>(submit: () => Promise<T>): Promise<T> => alone(submit);

export function pendingMoneyAtClose(sessionId: number): string {
  const business = getActiveDrainBusinessId();
  return JSON.stringify([
    ...useOfflineQueueStore.getState().latest().filter((row) =>
      row.businessId === business && Number(row.sessionId ?? row.order.sessionId) === sessionId
    ),
    ...withoutDismissed(useCashMovementQueueStore.getState().latest()).filter((row) =>
      row.businessId === business && cashSessionIds(row).has(sessionId)
    ),
  ].map(({ id, retries, status }) => [id, retries, status]));
}

/** Whether this tab is sending, or waits for its turn to. */
export const isSending = (): boolean => isDraining(ALL_QUEUES);

/** Resolves once this tab sends nothing, or after a minute: another tab may never give its turn back. */
export async function whenSent(): Promise<void> {
  await step(() => withinLimit(runNextDrain(ALL_QUEUES, async () => undefined)));
}

/** One step of a pass. Whatever goes wrong in it, the next step still runs. */
async function step<T>(send: () => Promise<T>): Promise<T | null> {
  try {
    return await send();
  } catch {
    return null;
  }
}

interface WhichSales {
  includeFailed?: boolean;
  byHand?: boolean;
}

async function sendMoney(sales: WhichSales): Promise<SendResult> {
  const orders = await step(() => syncPendingOfflineOrders(undefined, sales));
  if (orders?.stopped) return total(orders);
  const entries = await step(() => syncPendingCashMovements());
  return total(orders, entries);
}

async function sendInOrder(sales: WhichSales): Promise<PassResult> {
  if (!getActiveDrainBusinessId()) return { ...total(), photosWaiting: false, slipsWaiting: false, discardsWaiting: false };
  const money = await sendMoney(sales);
  const photos = hasTurn() ? await step(() => withinLimit(syncPendingReceiptPhotos())) : null;
  // A slip print waits for its entry, sent just above.
  const slips = hasTurn() ? await step(() => withinLimit(syncPendingSlipPrints())) : null;
  useCashMovementQueueStore.getState().latest();
  const closes = await step(() => syncPendingSessionCloses());
  const stockUses = await step(() => syncPendingStockUses());
  const discards = hasTurn() ? await step(() => withinLimit(syncPendingStockDiscards())) : null;
  return {
    ...total(money, closes, stockUses),
    photosWaiting: photos ? Boolean(photos.tryAgain) : true,
    slipsWaiting: slips ? Boolean(slips.tryAgain) : true,
    discardsWaiting: discards ? Boolean(discards.tryAgain) : true,
  };
}

function total(...results: (SendResult | null)[]): SendResult {
  return results.reduce<SendResult>(
    (sum, result) => ({
      attempted: sum.attempted + (result?.attempted ?? 0),
      synced: sum.synced + (result?.synced ?? 0),
      failed: sum.failed + (result?.failed ?? 0),
    }),
    { attempted: 0, synced: 0, failed: 0 }
  );
}

/** Sends what is waiting. Calls that arrive together share one pass. */
export function sendWaiting(): Promise<PassResult> {
  return runExclusiveDrain('automatic', () => alone(() => sendInOrder({})));
}

/**
 * "Sync all": what is waiting, and the sales that failed before. A cash entry
 * or a close that failed before has its own button: the cashier may have typed
 * the entry again, and the register may have kept selling.
 */
export function sendAll(): Promise<SendResult> {
  return alone(() => sendInOrder({ includeFailed: true, byHand: true }));
}

/**
 * Sends the waiting sales and cash entries ahead of a close made now. Gives up
 * waiting after `limitMs`, so a stuck request never keeps the register open.
 */
export async function sendBeforeClose(limitMs = 20_000): Promise<void> {
  await step(() => withinLimit(alone(() => sendMoney({ byHand: true })), limitMs));
}

/** Another send, perhaps in another tab, finished the entry while its button waited for its turn. */
function isGone(store: { getState: () => { latest: () => { id: string }[] } }, id: string): boolean {
  return !store.getState().latest().some((entry) => entry.id === id);
}

export function sendOneOrder(id: string): Promise<boolean> {
  return alone(async () => isGone(useOfflineQueueStore, id) || retryOfflineOrder(id));
}

export function sendOneEntry(id: string): Promise<boolean> {
  return alone(async () => isGone(useCashMovementQueueStore, id) || retryCashMovement(id));
}

/** Null when the entry left the queue meanwhile: another tab sent it, or somebody discarded it there. */
export function sendOneStockUse(id: string): Promise<boolean | null> {
  return alone(async () => (isGone(useStockUseQueueStore, id) ? null : retryStockUse(id)));
}

export type CloseRetry = { sent: true } | { sent: false; left: number };

/**
 * Sends one close, after what still waits in its session. When something is
 * left that the cashier has not decided about, the close stays and `left` says
 * how many: entries still waiting, and sales that got no answer just now.
 * `anyway` cannot bypass an unresolved legacy cash posting.
 */
export async function sendOneClose(id: string, anyway = false): Promise<CloseRetry> {
  const store = useSessionCloseQueueStore.getState();
  const entry = structuredClone(store.latest().find((row) => row.id === id));
  if (!entry || !canSendClose(entry)) return { sent: false, left: 0 };
  const stopped = (): CloseRetry | null => {
    if (!hasTurn() || !canSendClose(entry)) return { sent: false, left: 0 };
    const row = store.latest().find((candidate) => candidate.id === id);
    if (!row) return { sent: true };
    return sameQueuedClose(row, entry) && row.retries === entry.retries ? null : { sent: false, left: 0 };
  };
  return alone(async () => {
    const before = stopped();
    if (before) return before;
    const sessionId = entry.scope.sessionId;
    if (sessionId && !anyway) {
      const seen = countUnanswered(sessionId);
      await sendMoney({ byHand: true });
      const after = stopped();
      if (after) return after;
      // A held entry is never optional. Only server discovery can authorize a closed snapshot replay.
      const optional = countWaiting(sessionId) - unresolvedLegacyCash(sessionId);
      const left = optional + Math.max(0, countUnanswered(sessionId) - seen);
      if (left > 0) return { sent: false, left };
    }
    store.requeueStalled(id);
    if (await retrySessionClose(id)) return { sent: true };
    return stopped() ?? { sent: false, left: 0 };
  });
}
