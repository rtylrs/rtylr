import { markDrawerMovement } from '../close-session/drawerMovement';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import {
  storedCashReservation,
  useCashMovementQueueStore,
  type CashMovementPayload,
  type QueuedCashMovement,
  type QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { queuedOriginal } from '../../shared/stores/undoneEntries';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { closeIdentity } from '../close-session/closeIdentity';
import { DrawerTradeError, withDrawerTrade } from '../close-session/drawerTrade';
import { withinLimit } from '../offline-queue/sendLimit';
import { ownsSendTurn } from '../offline-queue/tabTurn';
import { captureCashReservation, observeLateCashResult } from './cashReservation';

interface Posting {
  origin?: string;
  activeSessionId?: number | null;
  resolveSessionId: () => Promise<number>;
}

export interface MovementTransport {
  syncMovement: (action: QueuedCashMovementAction, payload: CashMovementPayload, businessId: string) => Promise<void>;
  enqueueMovement: (
    movement: Pick<QueuedCashMovement, 'action' | 'payload'> & { reserve: true; businessId: string }
  ) => QueuedCashMovement | void;
}

export function submitCashMovement(
  context: Posting,
  action: QueuedCashMovementAction,
  payloadFor: (id: number) => CashMovementPayload,
  { syncMovement, enqueueMovement }: MovementTransport,
  apply: () => void
) {
  const { origin = closeIdentity(), activeSessionId, resolveSessionId } = context;
  return withDrawerTrade(origin, activeSessionId, resolveSessionId, async ({ scope, assertCurrent }) => {
    const payload = payloadFor(scope.sessionId);
    const key = action === 'swap' ? payload.swap?.swap_key : payload.client_entry_id;
    const operator = () => useEmployeeSessionStore.getState().employee?.operatorToken;
    if (!key || key.trim().length < 8 || scope.kind !== 'pin' || payload.branch_id !== scope.locationId ||
        payload.terminal_id !== scope.terminalId || String(payload.employee_id) !== scope.userId ||
        !payload.operator_token || payload.operator_token !== operator()) throw new DrawerTradeError();
    assertCurrent();
    const store = useCashMovementQueueStore.getState();
    const entry = enqueueMovement({ action, payload, businessId: scope.businessId, reserve: true });
    if (!entry) throw new DrawerTradeError();
    const claim = structuredClone(entry);
    const finish = captureCashReservation(claim);
    try {
      if (!storedCashReservation(claim) || operator() !== payload.operator_token ||
          claim.action !== action || claim.businessId !== scope.businessId ||
          claim.staged?.accountId !== scope.accountId || claim.staged.posUserId !== scope.posUserId ||
          JSON.stringify(claim.payload) !== JSON.stringify(payload)) throw new DrawerTradeError();
      assertCurrent();
      if (!markDrawerMovement(scope.businessId, scope.sessionId)) throw new DrawerTradeError();
      assertCurrent();
    } catch {
      if (ownsSendTurn()) store.finishReservation(claim, 'retired');
      throw new DrawerTradeError();
    }

    let answered = false;
    let request: Promise<void> | undefined;
    // An undo goes after the entry it undoes, or the server would not know that entry.
    let queued = !!queuedOriginal(payload.undoes, useCashMovementQueueStore.getState().latest());
    try {
      if (!queued) {
        request = syncMovement(action, payload, scope.businessId).finally(() => { answered = true; });
        await withinLimit(request);
      }
    } catch (error) {
      if (!isRetryableTransportError(error)) {
        await finish(false);
        throw error;
      }
      if (request && !answered) {
        observeLateCashResult(claim, request);
        try {
          if (ownsSendTurn() && storedCashReservation(claim)) store.finishReservation(claim, 'failed');
        } catch {
          // Recovery puts the original staged row on hold when storage becomes readable.
          console.warn('Could not verify the timed out cash reservation');
        }
        return true;
      }
      queued = true;
    }
    const settled = await finish(queued);
    if (settled) {
      try {
        assertCurrent();
      } catch {
        return queued;
      }
      apply();
    }
    return queued;
  });
}
