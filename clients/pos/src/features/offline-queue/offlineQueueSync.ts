import { closeIdentity, subscribeCloseIdentity, trustedSessionId } from '../close-session/closeIdentity';
import { DrawerTradeError } from '../close-session/drawerTrade';
import { drawerMovement, markDrawerMovement, queuedDrawerId } from '../close-session/drawerMovement';
import { BUSINESS_ID_HEADER, createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import { OrderPaymentServiceClient } from '@voxire/voxie/pos/orders/payments/v1/client';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import type { OfflineQueueEntryMeta } from '../../shared/stores/offlineQueueStore';
import type { OfflineQueuedOrder } from '../../shared/types/pos';
import { isKeyAlreadyUsed } from '../../shared/utils/errorClassify';
import { syncQueuedOrders, type SyncOrder } from './syncOfflineQueue';
import { runExclusiveDrain } from './drainGuard';
import { oldestFirst } from './queueOrder';
import { createRetryRule, createServerGate } from './retryRule';
import {
  entryMatchesActiveBusiness,
  getActiveDrainBusinessId,
} from './queueBusinessGuard';

const orderClient = createOneKitClient(OrderServiceClient, 'pos');
const paymentClient = createOneKitClient(OrderPaymentServiceClient, 'pos');

/**
 * ProcessPayment answers 409 "Order is already paid" for an order it has
 * already settled. Re-issuing the charge is the expected way to recover from a
 * crash between the charge succeeding and the queue entry being marked synced,
 * so this is a success, not a failure. So is a key that already paid another
 * order: the first send of this sale got through after all.
 */
function isAlreadyPaid(error: unknown): boolean {
  if (isKeyAlreadyUsed(error)) return true;
  const statusCode = (error as { statusCode?: unknown } | null | undefined)?.statusCode;
  if (statusCode !== 409) return false;
  return getOneKitErrorMessage(error, '').toLowerCase().includes('already paid');
}

/**
 * Total the server will compute from the same line items, used for entries
 * persisted before the tender moved onto the queue entry.
 *
 * Mirrors `Edit::totals` in `services/onion/contexts/pos-orders/src/domain/resume.rs`
 * operation for operation, because the two have to agree
 * to the cent: the server compares this figure against its own total with no
 * tolerance (ComputeChange rejects amountPaid < total), so a cent out in either
 * direction either strands the sale as "payment insufficient" or overstates the
 * change due. The algebraically equivalent `x * (1 - p)` / `x * (1 + t)` form
 * this replaces rounded differently from the server's
 * `subtotal - subtotal * p` / `subtotal + tax`, which is what let the two drift
 * across a half-cent boundary. The server's flat-discount term is left out
 * because CreateOrderItemInput carries no discount_amount, so that branch is
 * unreachable for this payload.
 *
 * The server persists the total as DECIMAL after two-decimal formatting, so the
 * figure is converted to a 2-decimal number the same way rather than by
 * Math.round(x * 100), whose double rounding can land a cent away.
 */
function payloadOrderTotal(order: CreateOrderRequest): number {
  let subtotal = 0;
  let taxAmount = 0;
  for (const item of order.items ?? []) {
    const lineSubtotal = (item.unitPrice ?? 0) * (item.quantity ?? 0);
    const lineAfterPercentage = lineSubtotal - lineSubtotal * ((item.discountPct ?? 0) / 100);
    subtotal += lineAfterPercentage;
    taxAmount += lineAfterPercentage * ((item.taxRate ?? 0) / 100);
  }
  return Number((subtotal + taxAmount).toFixed(2));
}

/**
 * The money and the key this entry will be charged under, written back before
 * the first send. An entry persisted by an older build has neither, and minting
 * a fresh key on every drain would re-charge a sale the first attempt already
 * committed; persisting the replacement makes the next attempt reuse it.
 */
function replayStateFor(entry: OfflineQueuedOrder): OfflineQueueEntryMeta {
  const tender = entry.tender;
  const complete = { tender, idempotencyKey: entry.idempotencyKey };
  if (complete.idempotencyKey && tender && tender.amountPaid > 0 && tender.localOrderId) {
    return { tender, idempotencyKey: complete.idempotencyKey };
  }
  const repaired: OfflineQueueEntryMeta = {
    tender:
      tender && tender.amountPaid > 0 && tender.localOrderId
        ? tender
        : {
            // Nothing recorded what was tendered, so the best available figure
            // is the total the server itself will compute from the lines.
            paymentMethod: tender?.paymentMethod ?? entry.order.paymentMethod ?? 'cash',
            amountPaid: payloadOrderTotal(entry.order),
            localOrderId: entry.id,
          },
    idempotencyKey: complete.idempotencyKey || crypto.randomUUID(),
  };
  useOfflineQueueStore.getState().ensureReplayable(entry.id, repaired);
  return repaired;
}

/**
 * Replays one queued order: create it, then charge it.
 *
 * The charge is the load-bearing half. `CreateOrder` only writes a pending /
 * unpaid row, and every money surface (day summary, session totals, receipts,
 * dashboard) filters on `payment_status = 'paid'`; `deductSoldStock` only runs
 * inside ProcessPayment. Creating without charging therefore records a sale
 * that took cash but is worth nothing and consumed no stock.
 */
export const replayQueuedOrder: SyncOrder = async (entry) => {
  const live = useOfflineQueueStore.getState().latest().find((q) => q.id === entry.id) ?? entry;
  const { tender, idempotencyKey } = replayStateFor(live);

  const businessHeaders: Record<string, string> = live.businessId
    ? { [BUSINESS_ID_HEADER]: live.businessId }
    : {};

  let orderId = live.serverOrderId;
  if (!orderId) {
    const sessionId = queuedDrawerId(live.sessionId, live.order.sessionId);
    const revision = sessionId > 0 && entryMatchesActiveBusiness(live.businessId, getActiveDrainBusinessId())
      ? drawerMovement(sessionId) : null;
    const identity = closeIdentity();
    const drawer = trustedSessionId();
    const stop = subscribeCloseIdentity();
    const created = await (Object.keys(businessHeaders).length > 0
      ? orderClient.createOrder(entry.order, { headers: businessHeaders })
      : orderClient.createOrder(entry.order)).finally(stop);
    const createdId = String(created?.orderId ?? '');
    if (!/^[1-9][0-9]*$/.test(createdId)) {
      throw new Error('Create order did not return an order id');
    }
    // Persisted before the charge. A crash from here on replays this charge,
    // which MarkOrderPaid makes a no-op, instead of creating a second sale.
    // This answer may come after a Retry, in this tab or another. The sale is never charged on two
    // orders: one that has left the queue was finished by the Retry or
    // cleared, and otherwise both charge the order that was stored first.
    const queued = useOfflineQueueStore.getState().latest().find((q) => q.id === entry.id);
    if (!queued) return;
    if (queued.businessId !== live.businessId || queuedDrawerId(queued.sessionId, queued.order.sessionId) !== sessionId)
      throw new DrawerTradeError();
    orderId = queued.serverOrderId ?? createdId;
    if (!queued.serverOrderId) useOfflineQueueStore.getState().recordServerOrderId(entry.id, createdId);
    if (sessionId !== 0 && (!revision || identity !== closeIdentity() || drawer !== trustedSessionId() ||
        !entryMatchesActiveBusiness(live.businessId, getActiveDrainBusinessId()) ||
        drawerMovement(sessionId) !== revision)) throw new DrawerTradeError();
  }

  try {
    await paymentClient.processPayment(
      {
        orderId,
        paymentMethod: tender.paymentMethod,
        amountPaid: tender.amountPaid,
        // A sale taken in more than one currency replays its cash lines at
        // the rates the till had when it was taken.
        ...(tender.cashTendered?.length
          ? {
              cashTendered: tender.cashTendered,
              ...(tender.changeGiven?.length ? { changeGiven: tender.changeGiven } : {}),
              ...(tender.orderExchangeRate ? { orderExchangeRate: tender.orderExchangeRate } : {}),
            }
          : {}),
      },
      // The key the sale was queued under, hours after the tap if the till was
      // offline. Reusing it is what makes this the same action rather than a
      // second one; the server rejects the POST with 428 if it is missing.
      { headers: { 'Idempotency-Key': idempotencyKey, ...businessHeaders } }
    );
  } catch (error) {
    if (!isAlreadyPaid(error)) throw error;
  }
};

function sendOrders(entries: OfflineQueuedOrder[], syncOrder: SyncOrder, askFirst = true) {
  const { retry, markSynced, markFailed, markWaiting, latest } = useOfflineQueueStore.getState();
  const gate = createServerGate();
  const identity = closeIdentity();
  return syncQueuedOrders({
    entries,
    syncOrder,
    beforeRetry: (entry) => {
      const sessionId = queuedDrawerId(entry.sessionId, entry.order.sessionId);
      return entryMatchesActiveBusiness(entry.businessId, getActiveDrainBusinessId()) &&
        (sessionId === 0 || (identity === closeIdentity() && markDrawerMovement(entry.businessId, sessionId)));
    },
    retry,
    markSynced,
    markFailed,
    // Without an id from the server the first send may have created the order,
    // and a second one would leave an extra unpaid order behind.
    keepWaiting: createRetryRule({ canSendTwice: (entry) => Boolean(entry.serverOrderId), markWaiting, gate }),
    gate: askFirst ? gate : undefined,
    readEntry: (id) => latest().find((q) => q.id === id),
  });
}

/** How long sales rest after the 2nd and the 3rd of them got no answer. */
const REST_MS = [0, 0, 5 * 60_000, 15 * 60_000];
const RECENT_MS = 60 * 60_000;

/**
 * The server can answer and still fail to create orders. Each sale tried then
 * is left to the cashier, so after a few of them the others rest for a while
 * instead of going the same way one by one.
 */
function restsAfterFailures(entries: OfflineQueuedOrder[], now: number): boolean {
  const ages = entries
    .filter((entry) => entry.status === 'failed' && entry.unanswered && entry.failedAt)
    .map((entry) => now - Date.parse(entry.failedAt ?? ''))
    .filter((age) => age >= 0 && age < RECENT_MS);
  return Math.min(...ages) < REST_MS[Math.min(ages.length, REST_MS.length - 1)];
}

/**
 * Sends every waiting order; `includeFailed` also sends the ones that failed
 * before, and `byHand` does not wait for a rest to end.
 */
export async function syncPendingOfflineOrders(
  syncOrder: SyncOrder = replayQueuedOrder,
  { includeFailed = false, byHand = false }: { includeFailed?: boolean; byHand?: boolean } = {}
): ReturnType<typeof syncQueuedOrders> {
  return runExclusiveDrain('orders', () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return Promise.resolve({ attempted: 0, synced: 0, failed: 0 });
    }
    // Recover entries stranded in 'syncing' by a crash before filtering.
    useOfflineQueueStore.getState().requeueStalled();
    const own = useOfflineQueueStore
      .getState()
      .queue.filter((entry) => entryMatchesActiveBusiness(entry.businessId, activeBusinessId));
    const resting = !byHand && restsAfterFailures(own, Date.now());
    const eligible = own.filter(
      (entry) =>
        (entry.status === 'pending' || includeFailed) && !(resting && !entry.serverOrderId)
    );
    return sendOrders(oldestFirst(eligible), syncOrder);
  });
}

/** Sends one order without asking first whether the server answers: somebody pressed its button. */
export async function retryOfflineOrder(id: string, syncOrder: SyncOrder = replayQueuedOrder): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  const entry = useOfflineQueueStore.getState().latest().find((q) => q.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;
  const result = await sendOrders([entry], syncOrder, false);
  return result.synced === 1;
}
