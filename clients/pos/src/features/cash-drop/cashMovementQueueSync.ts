import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { CashServiceClient } from '@voxire/voxie/pos/cash/v1/client';
import type {
  CashAdjustRequest,
  CashDropRequest,
  CashPickupRequest,
  CreateCurrencySwapRequest,
  CreateRegisterEntryRequest,
} from '@voxire/voxie/pos/cash/v1/types';
import {
  useCashMovementQueueStore,
  type CashMovementPayload,
  type CurrencySwapPayload,
  type QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { syncQueuedCashMovements } from './syncCashMovementQueue';
import { runExclusiveDrain } from '../offline-queue/drainGuard';
import {
  entryMatchesActiveBusiness,
  getActiveDrainBusinessId,
} from '../offline-queue/queueBusinessGuard';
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

function buildCashRequest(
  payload: CashMovementPayload
): CashDropRequest | CashPickupRequest | CashAdjustRequest {
  return {
    branchId: id(payload.branch_id),
    terminalId: id(payload.terminal_id),
    sessionId: id(payload.session_id),
    employeeId: id(payload.employee_id),
    amount: payload.amount,
    reason: payload.reason ?? '',
  };
}

/** The Register entry type each Cash screen action is stored as. A swap is two entries of its own. */
export const REGISTER_ENTRY_TYPE: Record<Exclude<QueuedCashMovementAction, 'swap'>, string> = {
  drop: 'drop',
  paid_out: 'cash_out',
  paid_in: 'cash_in',
  expense: 'expense',
};

export function buildRegisterEntryRequest(
  action: Exclude<QueuedCashMovementAction, 'swap'>,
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

export const syncCashMovementWithApi: SyncMovement = async (action, payload, businessId) => {
  // Never re-bind a queued movement to whatever session happens to be open.
  if (!Number.isInteger(payload.session_id) || payload.session_id <= 0) {
    throw new Error('Queued cash movement is missing its originating register session ID.');
  }
  const opts = businessId ? { headers: { [BUSINESS_ID_HEADER]: businessId } } : undefined;

  if (action === 'swap') {
    if (!payload.swap) {
      throw new Error('Queued currency swap is missing its two sides.');
    }
    const swap = buildCurrencySwapRequest({ ...payload, swap: payload.swap });
    if (opts) {
      await cashClient.createCurrencySwap(swap, opts);
    } else {
      await cashClient.createCurrencySwap(swap);
    }
    return;
  }

  // Entries queued before this version carry no id; they keep the endpoints
  // they were made for, which now store the same types.
  if (payload.client_entry_id) {
    const clientEntryId = payload.client_entry_id;
    const entry = buildRegisterEntryRequest(action, { ...payload, client_entry_id: clientEntryId });
    const response = opts
      ? await cashClient.createRegisterEntry(entry, opts)
      : await cashClient.createRegisterEntry(entry);
    // A receipt photo kept for this entry can be attached now that it has an
    // id. A failed attach stays on the device for the next drain; it never
    // fails the entry, which is already recorded.
    const entryId = response.entry?.id;
    if (entryId) void receiptEntryRecorded(clientEntryId, String(entryId)).catch(() => undefined);
    return;
  }

  // The older endpoints have no expense, and would store it as cash in.
  if (action === 'expense') {
    throw new Error('Queued expense is missing its entry ID.');
  }

  const request = buildCashRequest(payload);

  if (action === 'drop') {
    if (opts) {
      await cashClient.cashDrop(request, opts);
    } else {
      await cashClient.cashDrop(request);
    }
    return;
  }

  if (action === 'paid_out') {
    if (opts) {
      await cashClient.cashPickup(request, opts);
    } else {
      await cashClient.cashPickup(request);
    }
    return;
  }

  if (opts) {
    await cashClient.cashAdjust(request, opts);
  } else {
    await cashClient.cashAdjust(request);
  }
};

export async function syncPendingCashMovements(
  syncMovement: SyncMovement = syncCashMovementWithApi
): Promise<{ attempted: number; synced: number; failed: number }> {
  return runExclusiveDrain('cash-movements', () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return Promise.resolve({ attempted: 0, synced: 0, failed: 0 });
    }
    const store = useCashMovementQueueStore.getState();
    // Recover entries stranded in 'syncing' by a crash before filtering.
    store.requeueStalled();
    const pending = useCashMovementQueueStore
      .getState()
      .queue.filter(
        (entry) =>
          entry.status === 'pending' && entryMatchesActiveBusiness(entry.businessId, activeBusinessId)
      );

    return syncQueuedCashMovements({
      entries: pending,
      syncMovement,
      retry: store.retry,
      markSynced: store.markSynced,
      markFailed: store.markFailed,
      readEntry: (id) => useCashMovementQueueStore.getState().queue.find((q) => q.id === id),
    });
  });
}

export async function syncAllCashMovements(
  syncMovement: SyncMovement = syncCashMovementWithApi
): Promise<{ attempted: number; synced: number; failed: number }> {
  return runExclusiveDrain('cash-movements', () => {
    const activeBusinessId = getActiveDrainBusinessId();
    if (!activeBusinessId) {
      return Promise.resolve({ attempted: 0, synced: 0, failed: 0 });
    }
    const store = useCashMovementQueueStore.getState();
    store.requeueStalled();
    const eligible = useCashMovementQueueStore
      .getState()
      .queue.filter((entry) => entryMatchesActiveBusiness(entry.businessId, activeBusinessId));

    return syncQueuedCashMovements({
      entries: eligible,
      syncMovement,
      retry: store.retry,
      markSynced: store.markSynced,
      markFailed: store.markFailed,
      readEntry: (id) => useCashMovementQueueStore.getState().queue.find((q) => q.id === id),
    });
  });
}

export async function retryCashMovement(
  id: string,
  syncMovement: SyncMovement = syncCashMovementWithApi
): Promise<boolean> {
  const activeBusinessId = getActiveDrainBusinessId();
  if (!activeBusinessId) return false;
  const store = useCashMovementQueueStore.getState();
  const entry = store.queue.find((item) => item.id === id);
  if (!entry || !entryMatchesActiveBusiness(entry.businessId, activeBusinessId)) return false;

  const result = await syncQueuedCashMovements({
    entries: [entry],
    syncMovement,
    retry: store.retry,
    markSynced: store.markSynced,
    markFailed: store.markFailed,
    readEntry: (entryId) => useCashMovementQueueStore.getState().queue.find((q) => q.id === entryId),
  });

  return result.synced === 1;
}
