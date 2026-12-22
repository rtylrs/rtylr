import { BUSINESS_ID_HEADER, createOneKitClient, readTokenFromCookie, readTokenUserId } from '@voxire/api';
import { ApiError, CashServiceClient } from '@voxire/voxie/pos/cash/v1/client';
import { getHydratedBusinessId } from '../../shared/services/storage/tenantHydration';
import {
  storedCashMatches,
  useCashMovementQueueStore as cash,
  type LegacyCashLink,
  type QueuedCashMovement,
} from '../../shared/stores/cashMovementQueueStore';
import { pinSignInRemainingMs, useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useUserStore } from '../../shared/stores/userStore';
import { REGISTER_ENTRY_TYPE } from '../cash-drop/cashMovementQueueSync';
import { getActiveDrainBusinessId } from './queueBusinessGuard';
import { alone } from './sendQueues';
import { hasBrowserTurn, hasTurn } from './tabTurn';
import { withinLimit } from './sendLimit';

export interface CashLinkEvidence {
  movementId: string;
  currency: string;
  evidence: string;
}

export type CashLinkResult =
  'linked' | 'invalid' | 'stale' | 'storage' | 'denied' | 'conflict' | 'uncertain' | 'unavailable';

const client = createOneKitClient(CashServiceClient, 'pos');
const validId = (id: unknown): id is string =>
  typeof id === 'string' && /^[1-9]\d{0,18}$/.test(id) && BigInt(id) <= 9223372036854775807n;
const positive = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value > 0;

function deviceAccount(entry: QueuedCashMovement) {
  const deviceId = readTokenUserId(readTokenFromCookie());
  const businessId = getActiveDrainBusinessId();
  const user = useUserStore.getState();
  if (
    !validId(businessId) ||
    businessId !== entry.businessId ||
    businessId !== getHydratedBusinessId() ||
    !validId(deviceId) ||
    !user.isAuthenticated ||
    user.businessId !== businessId ||
    user.userId !== deviceId
  )
    return null;
  return { deviceId, businessId };
}

function identity(entry: QueuedCashMovement) {
  const account = deviceAccount(entry);
  const { employee, isActive, loading } = useEmployeeSessionStore.getState();
  if (
    !account ||
    !isActive ||
    loading ||
    !employee ||
    employee.locationId !== entry.locationId ||
    !validId(employee.id) ||
    !validId(employee.posUserId) ||
    !employee.operatorToken?.trim() ||
    !pinSignInRemainingMs(employee, Date.now())
  )
    return null;
  return { ...account, employee, token: employee.operatorToken };
}

function prepare(
  entry: QueuedCashMovement,
  proof: CashLinkEvidence | undefined,
  actor: NonNullable<ReturnType<typeof identity>>
): LegacyCashLink | null {
  const { payload, action, id, queuedAt } = entry;
  const type = action === 'drop' || action === 'paid_in' || action === 'paid_out' ? REGISTER_ENTRY_TYPE[action] : null;
  if (
    !proof ||
    !type ||
    !payload ||
    entry.status !== 'failed' ||
    !/^cm_[a-z0-9]{1,61}$/.test(id) ||
    payload.client_entry_id != null ||
    payload.swap != null ||
    !Number.isFinite(Date.parse(queuedAt)) ||
    !positive(payload.branch_id) ||
    payload.branch_id !== entry.locationId ||
    !positive(payload.session_id) ||
    payload.session_id !== entry.sessionId ||
    !positive(payload.terminal_id) ||
    !positive(payload.employee_id) ||
    String(payload.employee_id) !== entry.userId ||
    !Number.isFinite(payload.amount) ||
    !Number.isSafeInteger(Math.round(payload.amount * 1000)) ||
    payload.amount <= 0 ||
    !/^\d+(\.\d{1,3})?$/.test(String(payload.amount)) ||
    typeof payload.reason !== 'string' ||
    !payload.reason.trim() ||
    [...payload.reason].length > 2000 ||
    !validId(proof.movementId) ||
    typeof proof.currency !== 'string' ||
    !/^[A-Z]{3}$/.test(proof.currency) ||
    (payload.currency != null && payload.currency !== proof.currency) ||
    typeof proof.evidence !== 'string' ||
    !proof.evidence.trim() ||
    [...proof.evidence].length > 255
  )
    return null;
  return {
    queuedAt,
    cashierId: entry.userId,
    deviceId: actor.deviceId,
    managerId: actor.employee.id,
    rosterId: actor.employee.posUserId,
    request: {
      queueId: id,
      businessId: actor.businessId,
      branchId: String(payload.branch_id),
      sessionId: String(payload.session_id),
      terminalId: String(payload.terminal_id),
      type,
      amount: String(payload.amount),
      reason: payload.reason,
      currency: proof.currency,
      movementId: proof.movementId,
      evidence: proof.evidence,
    },
  };
}

function current(entry: QueuedCashMovement, actor: NonNullable<ReturnType<typeof identity>>): boolean {
  const now = identity(entry);
  if (!hasTurn() || now?.deviceId !== actor.deviceId || now.employee !== actor.employee || now.token !== actor.token)
    return false;
  if (cash.getState().queue.filter((item) => item.id === entry.id).length !== 1) return false;
  const matches = cash
    .getState()
    .latest()
    .filter((item) => item.id === entry.id);
  return matches.length === 1 && matches[0] === entry && storedCashMatches(entry);
}

/** Only a manager's explicit action can submit or repeat a link. Never replay the underlying cash. */
export async function linkLegacyCashMovement(
  entry: QueuedCashMovement,
  proof?: CashLinkEvidence
): Promise<CashLinkResult> {
  const actor = identity(entry);
  if (!actor || (entry.legacyLink && proof)) return 'invalid';
  if (!['manager', 'owner', 'admin'].includes(actor.employee.role?.toLowerCase())) return 'denied';
  if (!entry.legacyLink && !navigator.locks) return 'unavailable';
  const link = prepare(entry, proof ?? entry.legacyLink?.request, actor);
  if (!link || (entry.legacyLink && JSON.stringify(link) !== JSON.stringify(entry.legacyLink))) return 'invalid';
  try {
    return await alone<CashLinkResult>(async () => {
      if (!entry.legacyLink && !hasBrowserTurn()) return 'unavailable';
      if (!current(entry, actor)) return 'stale';
      if (!entry.legacyLink && !cash.getState().setLink(entry, link)) return 'storage';
      const pending = cash.getState().queue.find((item) => item.id === entry.id);
      if (!pending || JSON.stringify(pending.legacyLink) !== JSON.stringify(link) || !current(pending, actor))
        return 'stale';
      let response;
      try {
        response = await withinLimit(
          client.linkLegacyCashMovement(
            { ...link.request, operatorToken: actor.token },
            { headers: { [BUSINESS_ID_HEADER]: actor.businessId } }
          )
        );
      } catch (error) {
        // A refusal now cannot settle a previous request whose answer was lost.
        if (
          !entry.legacyLink &&
          hasBrowserTurn() &&
          error instanceof ApiError &&
          [400, 401, 403, 404, 409, 422].includes(error.statusCode)
        ) {
          if (deviceAccount(pending)?.deviceId !== actor.deviceId || !cash.getState().latest().includes(pending))
            return 'stale';
          if (!cash.getState().setLink(pending)) return 'storage';
          return [401, 403].includes(error.statusCode) ? 'denied' : 'conflict';
        }
        return 'uncertain';
      }
      if (
        response?.queueId !== entry.id ||
        response.movementId !== link.request.movementId ||
        (response.duplicate !== undefined && typeof response.duplicate !== 'boolean')
      )
        return 'uncertain';
      if (!current(pending, actor)) return 'stale';
      return cash.getState().finishLink(pending) ? 'linked' : 'storage';
    });
  } catch {
    return 'storage';
  }
}
