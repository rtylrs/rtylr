import { markDrawerMovement, queuedDrawerId } from '../close-session/drawerMovement';
import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { CashServiceClient } from '@voxire/voxie/pos/cash/v1/client';
import type {
  CreateCurrencySwapRequest,
  CreateRegisterEntryRequest,
  VoidRegisterEntryRequest,
} from '@voxire/voxie/pos/cash/v1/types';
import {
  canSendTwice,
  cashReservationStorage,
  storedCashReservation,
  useCashMovementQueueStore,
  type CashMovementPayload,
  type CurrencySwapPayload,
  type QueuedCashMovement,
  type QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { queuedOriginal } from '../../shared/stores/undoneEntries';
import type { UndoTarget } from '../../shared/stores/cashDrawerStore';
import { syncQueuedCashMovements } from './syncCashMovementQueue';
import { UnsendableEntryError, refusalCode } from '../../shared/utils/errorClassify';
import { runExclusiveDrain } from '../offline-queue/drainGuard';
import { oldestFirst } from '../offline-queue/queueOrder';
import { createRetryRule, createServerGate } from '../offline-queue/retryRule';
import {
  entryMatchesActiveBusiness,
  getActiveDrainBusinessId,
} from '../offline-queue/queueBusinessGuard';
import {
  canDispatchCash,
  captureCashReservation,
  recoverCashReservations,
  releaseRefusedUndo,
} from './cashReservation';
import { ownsSendTurn } from '../offline-queue/tabTurn';
import { withinLimit } from '../offline-queue/sendLimit';
import { activeCloseScope, closeIdentity, ownsCashEntry, trustedSessionId } from '../close-session/closeIdentity';
import { readSessionCount } from '../close-session/sessionCount';
import { readableCurrency } from '../open-session/drawerAccess';
import { receiptEntryRecorded } from '../register/receipt/receiptPhotoQueue';

type SyncMovement = (
  action: QueuedCashMovementAction,
  payload: CashMovementPayload,
  businessId?: string | null
) => Promise<void>;

const cashClient = createOneKitClient(CashServiceClient, 'pos');

function id(value: unknown): string {
  return value == null || value === '' ? '0' : String(value);
}

type EntryAction = Exclude<QueuedCashMovementAction, 'swap' | 'void'>;

/** The Register entry type each Cash screen action is stored as. A swap is two entries of its own. */
export const REGISTER_ENTRY_TYPE: Record<EntryAction, string> = {
  drop: 'drop',
  paid_out: 'cash_out',
  paid_in: 'cash_in',
  expense: 'expense',
};

export function buildRegisterEntryRequest(
  action: EntryAction,
  payload: CashMovementPayload & { client_entry_id: string }
): CreateRegisterEntryRequest {
  const request: CreateRegisterEntryRequest = {
    clientEntryId: payload.client_entry_id,
    type: REGISTER_ENTRY_TYPE[action],
    branchId: id(payload.branch_id),
    sessionId: id(payload.session_id),
    amount: payload.amount,
  };
  if (payload.terminal_id) request.terminalId = id(payload.terminal_id);
  if (payload.reason) request.reason = payload.reason;
  if (payload.note) request.note = payload.note;
  if (payload.occurred_at) request.occurredAt = payload.occurred_at;
  if (payload.currency) request.currency = payload.currency;
  if (payload.exchange_rate) request.exchangeRate = payload.exchange_rate;
  if (payload.source) request.source = payload.source;
  if (payload.reference_number) request.referenceNumber = payload.reference_number;
  if (payload.receipt_name) request.receiptName = payload.receipt_name;
  if (payload.description) request.description = payload.description;
  if (payload.category_id) request.categoryId = payload.category_id;
  if (payload.supplier_id) request.supplierId = payload.supplier_id;
  if (payload.supplier_name) request.supplierName = payload.supplier_name;
  if (payload.purchase_order_id) request.purchaseOrderId = payload.purchase_order_id;
  if (payload.items?.length) {
    request.items = payload.items.map((item) => ({
      productId: item.product_id,
      quantity: item.quantity,
      ...(item.unit_cost ? { unitCost: item.unit_cost } : {}),
      ...(item.purchase_order_item_id ? { purchaseOrderItemId: item.purchase_order_item_id } : {}),
    }));
  }
  if (payload.operator_token) request.operatorToken = payload.operator_token;
  return request;
}

export function buildCurrencySwapRequest(
  payload: CashMovementPayload & { swap: CurrencySwapPayload }
): CreateCurrencySwapRequest {
  const { swap } = payload;
  const request: CreateCurrencySwapRequest = {
    swapKey: swap.swap_key,
    branchId: id(payload.branch_id),
    sessionId: id(payload.session_id),
    outCurrency: swap.out_currency,
    outAmount: swap.out_amount,
    inCurrency: swap.in_currency,
    inAmount: swap.in_amount,
  };
  if (payload.terminal_id) request.terminalId = id(payload.terminal_id);
  if (swap.out_exchange_rate) request.outExchangeRate = swap.out_exchange_rate;
  if (swap.in_exchange_rate) request.inExchangeRate = swap.in_exchange_rate;
  if (payload.reason) request.reason = payload.reason;
  if (payload.occurred_at) request.occurredAt = payload.occurred_at;
  if (payload.operator_token) request.operatorToken = payload.operator_token;
  return request;
}

export function buildVoidEntryRequest(
  payload: CashMovementPayload & { client_entry_id: string; undoes: UndoTarget }
): VoidRegisterEntryRequest {
  const { undoes } = payload;
  const request: VoidRegisterEntryRequest = {
    voidKey: payload.client_entry_id,
    ...('swap_key' in undoes ? { swapKey: undoes.swap_key } : { clientEntryId: undoes.client_entry_id }),
    branchId: id(payload.branch_id),
    sessionId: id(payload.session_id),
    reason: payload.reason ?? '',
    operatorToken: payload.operator_token ?? '',
  };
  if (payload.note) request.note = payload.note;
  if (payload.occurred_at) request.occurredAt = payload.occurred_at;
  return request;
}

export const syncCashMovementWithApi: SyncMovement = async (action, payload, businessId) => {
  // Never re-bind a queued movement to whatever session happens to be open.
  if (!Number.isInteger(payload.session_id) || payload.session_id <= 0) {
    throw new UnsendableEntryError('Queued cash movement is missing its originating register session ID.');
  }
  if (!canSendTwice({ action, payload })) {
    throw new UnsendableEntryError('Queued cash movement requires an original entry or swap ID.');
  }
  const opts = businessId ? { headers: { [BUSINESS_ID_HEADER]: businessId } } : undefined;

  if (action === 'swap') {
    if (!payload.swap) {
      throw new UnsendableEntryError('Queued currency swap is missing its two sides.');
    }
    const swap = buildCurrencySwapRequest({ ...payload, swap: payload.swap });
    if (opts) {
      await cashClient.createCurrencySwap(swap, opts);
    } else {
      await cashClient.createCurrencySwap(swap);
    }
    return;
  }

  const clientEntryId = payload.client_entry_id;
  if (!clientEntryId) throw new UnsendableEntryError('Queued cash movement is missing its entry ID.');
  if (action === 'void') {
    if (!payload.undoes) throw new UnsendableEntryError('Queued undo does not say what it undoes.');
    const undo = buildVoidEntryRequest({ ...payload, client_entry_id: clientEntryId, undoes: payload.undoes });
    try {
      if (opts) {
        await cashClient.voidRegisterEntry(undo, opts);
      } else {
        await cashClient.voidRegisterEntry(undo);
      }
    } catch (error) {
      // Undone from another tab or till: the entry no longer counts, which is what was asked.
      if (refusalCode(error) !== 'register_entry_undone') throw error;
    }
    return;
  }
  const entry = buildRegisterEntryRequest(action, { ...payload, client_entry_id: clientEntryId });
  const response = opts
    ? await cashClient.createRegisterEntry(entry, opts)
    : await cashClient.createRegisterEntry(entry);
  // A receipt photo kept for this entry can be attached now that it has an
  // id. A failed attach stays on the device for the next drain; it never
  // fails the entry, which is already recorded.
  const entryId = response.entry?.id;
  if (entryId) void receiptEntryRecorded(clientEntryId, String(entryId)).catch(() => undefined);
};

/**
 * An undo waits while the entry it undoes is on this till. Once that entry has
 * failed, the undo fails with it, so it does not hold the close: both are then
 * sent by their own button, the entry first.
 */
function waitsForOriginal(entry: QueuedCashMovement): boolean {
  const { latest, retry, markFailed } = useCashMovementQueueStore.getState();
  const original = queuedOriginal(entry.payload.undoes, latest());
  if (original?.status === 'failed' && entry.status === 'pending') {
    // Taking it up drops the first send's reservation, which would hold the close.
    retry(entry.id);
    markFailed(entry.id, 'The entry it undoes has not been sent');
  }
  return !!original;
}

function sendEntries(entries: QueuedCashMovement[], syncMovement: SyncMovement, askFirst = true) {
  const { retry, markSynced, markFailed, markWaiting, latest } = useCashMovementQueueStore.getState();
  const gate = createServerGate();
  const identity = closeIdentity();
  return syncQueuedCashMovements({
    entries,
    syncMovement,
    beforeRetry: (entry) => {
      const sessionId = queuedDrawerId(entry.sessionId, entry.payload.session_id);
      return entryMatchesActiveBusiness(entry.businessId, getActiveDrainBusinessId()) &&
        (sessionId === 0 || (identity === closeIdentity() && markDrawerMovement(entry.businessId, sessionId)));
    },
    retry,
    markSynced,
    markFailed,
    keepWaiting: createRetryRule<QueuedCashMovement>({ canSendTwice, markWaiting, gate }),
    gate: askFirst ? gate : undefined,
    readEntry: (entryId) => {
      const entry = latest().find((q) => q.id === entryId);
      if (entry && canDispatchCash(entry) && entryMatchesActiveBusiness(entry.businessId, getActiveDrainBusinessId()) &&
          !waitsForOriginal(entry)) return entry;
    },
  });
}

export async function syncPendingCashMovements(
  syncMovement: SyncMovement = syncCashMovementWithApi
): Promise<{ attempted: number; synced: number; failed: number }> {
  return runExclusiveDrain('cash-movements', async () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return { attempted: 0, synced: 0, failed: 0 };
    }
    // Recover entries stranded in 'syncing' by a crash before filtering.
    const store = useCashMovementQueueStore.getState();
    store.requeueStalled(activeBusinessId);
    const holds = useCashMovementQueueStore.getState().queue;
    if (holds.some(entry => entry.staged && entry.businessId === activeBusinessId)) {
      await recoverCashReservations();
    }
    if (getActiveDrainBusinessId() !== activeBusinessId) return { attempted: 0, synced: 0, failed: 0 };
    const pending = useCashMovementQueueStore
      .getState()
      .queue.filter(
        (entry) =>
          entry.status === 'pending' && entryMatchesActiveBusiness(entry.businessId, activeBusinessId) && canDispatchCash(entry)
      );
    return sendEntries(oldestFirst(pending), syncMovement);
  });
}

async function reviewInterruptedPost(entry: QueuedCashMovement, send: SyncMovement): Promise<boolean> {
  const { payload, action } = entry;
  const origin = closeIdentity();
  const scope = activeCloseScope();
  const storage = cashReservationStorage(entry);
  const key = action === 'swap' ? payload.swap?.swap_key : payload.client_entry_id;
  if (!scope || !storage || entry.status !== 'failed' || !ownsCashEntry(scope, entry) ||
      entry.staged?.accountId !== scope.accountId || entry.staged.posUserId !== scope.posUserId ||
      typeof key !== 'string' || key.trim().length < 8 || !payload.operator_token ||
      payload.terminal_id !== scope.terminalId) return false;
  const current = () => ownsSendTurn() && origin === closeIdentity() && trustedSessionId() === scope.sessionId &&
    storage.readOutcome() === null && storedCashReservation(entry) &&
    useCashMovementQueueStore.getState().latest().some(row => JSON.stringify(row) === JSON.stringify(entry));
  try {
    if (!current()) return false;
    const count = await withinLimit(readSessionCount(origin));
    if (count.kind !== 'cash' || !readableCurrency(scope) || !current()) return false;
    const finish = captureCashReservation(entry);
    if (!markDrawerMovement(scope.businessId, scope.sessionId) || !current()) return false;
    await withinLimit(send(action, payload, scope.businessId));
    return await finish(false);
  } catch (error) {
    // An explicit retry with no confirmation stays on hold for the same operator.
    if (current()) releaseRefusedUndo(entry, error);
    return false;
  }
}

/** Sends one entry without asking first whether the server answers: somebody pressed its button. */
export async function retryCashMovement(
  id: string,
  syncMovement: SyncMovement = syncCashMovementWithApi
): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  if (!activeBusinessId) return false;
  const entry = useCashMovementQueueStore.getState().latest().find((item) => item.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;
  if (!canSendTwice(entry)) {
    if (entry.status !== 'failed') useCashMovementQueueStore.getState().requeueStalled(activeBusinessId, id);
    return false;
  }
  if (entry.staged && entry.status === 'failed') return reviewInterruptedPost(entry, syncMovement);
  if (!canDispatchCash(entry)) return false;

  const result = await sendEntries([entry], syncMovement, false);
  return result.synced === 1;
}
