import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { CashServiceClient } from '@voxire/voxie/pos/cash/v1/client';
import type {
  CashAdjustRequest,
  CashDropRequest,
  CashPickupRequest,
  CreateRegisterEntryRequest,
} from '@voxire/voxie/pos/cash/v1/types';
import {
  useCashMovementQueueStore,
  type CashMovementPayload,
  type QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { syncQueuedCashMovements } from './syncCashMovementQueue';
import { runExclusiveDrain } from '../offline-queue/drainGuard';
import {
  entryMatchesActiveBusiness,
  getActiveDrainBusinessId,
} from '../offline-queue/queueBusinessGuard';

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

/** The Register entry type each Cash screen action is stored as. */
export const REGISTER_ENTRY_TYPE: Record<QueuedCashMovementAction, string> = {
  drop: 'drop',
  paid_out: 'cash_out',
  paid_in: 'cash_in',
};

export function buildRegisterEntryRequest(
  action: QueuedCashMovementAction,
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
  if (payload.occurred_at) request.occurredAt = payload.occurred_at;
  if (payload.currency) request.currency = payload.currency;
  if (payload.exchange_rate) request.exchangeRate = payload.exchange_rate;
  if (payload.operator_token) request.operatorToken = payload.operator_token;
  return request;
}

export const syncCashMovementWithApi: SyncMovement = async (action, payload, businessId) => {
  // Never re-bind a queued movement to whatever session happens to be open.
  if (!Number.isInteger(payload.session_id) || payload.session_id <= 0) {
    throw new Error('Queued cash movement is missing its originating register session ID.');
  }
  const opts = businessId ? { headers: { [BUSINESS_ID_HEADER]: businessId } } : undefined;

  // Entries queued before this version carry no id; they keep the endpoints
  // they were made for, which now store the same types.
  if (payload.client_entry_id) {
    const entry = buildRegisterEntryRequest(action, { ...payload, client_entry_id: payload.client_entry_id });
    if (opts) {
      await cashClient.createRegisterEntry(entry, opts);
    } else {
      await cashClient.createRegisterEntry(entry);
    }
    return;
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
