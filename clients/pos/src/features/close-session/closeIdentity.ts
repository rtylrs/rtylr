import type { QueuedCashMovement } from '../../shared/stores/cashMovementQueueStore';
import {
  hasBusinessMismatch,
  onBusinessMismatch,
  readTokenFromCookie,
  readTokenUserId,
  resolveTenantBusinessId,
} from '@voxire/api';
import { pinSignInRemainingMs, useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { finalUndoRefusal } from '../../shared/stores/undoneEntries';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useUserStore } from '../../shared/stores/userStore';

let lastIdentity: string | undefined;
let revision = 0;

// Keep the device account and PIN employee distinct. A token refresh for
// the same person must not discard a count in progress.
export function closeIdentity(): string {
  const { userId, businessId } = useUserStore.getState();
  const { employee, isActive } = useEmployeeSessionStore.getState();
  const terminal = useTerminalContextStore.getState();
  const identity = JSON.stringify([
    resolveTenantBusinessId(),
    readTokenUserId(readTokenFromCookie()),
    businessId,
    userId,
    terminal.businessId,
    terminal.locationId,
    terminal.terminalId,
    isActive,
    hasBusinessMismatch(),
    Boolean(employee?.operatorToken),
    employee?.operatorTokenExpiresAt,
    employee?.id,
    employee?.posUserId,
    employee?.locationId,
    useRegisterSessionStore.getState().activeSession?.id,
  ]);
  // Returning to the same cashier or session cannot revive an earlier action.
  if (lastIdentity !== identity) {
    lastIdentity = identity;
    revision++;
  }
  return String(revision);
}

export function hasCloseAccount(): boolean {
  const business = resolveTenantBusinessId();
  const { businessId, userId } = useUserStore.getState();
  const terminal = useTerminalContextStore.getState();
  return Boolean(
    business &&
    userId &&
    readTokenUserId(readTokenFromCookie()) === userId &&
    (!businessId || businessId === business) &&
    (!terminal.businessId || terminal.businessId === business)
  );
}

// Notices outlive the session, but a late response must never close a new drawer.
export function captureCloseOwner(sessionId: number) {
  const business = resolveTenantBusinessId();
  const { userId } = useUserStore.getState();
  const sameAccount = () =>
    hasCloseAccount() &&
    resolveTenantBusinessId() === business &&
    useUserStore.getState().userId === userId;
  const sameSession = () =>
    sameAccount() && useRegisterSessionStore.getState().activeSession?.id === sessionId;
  return { userId, sameAccount, sameSession };
}

export function subscribeCloseIdentity(notify?: () => void): () => void {
  const refresh = () => {
    closeIdentity();
    notify?.();
  };
  const stop = [
    useRegisterSessionStore.subscribe(refresh),
    useEmployeeSessionStore.subscribe(refresh),
    useTerminalContextStore.subscribe(refresh),
    useUserStore.subscribe(refresh),
    onBusinessMismatch(refresh),
  ];
  window.addEventListener('focus', refresh);
  document.addEventListener('visibilitychange', refresh);
  return () => {
    stop.forEach((unsubscribe) => unsubscribe());
    window.removeEventListener('focus', refresh);
    document.removeEventListener('visibilitychange', refresh);
  };
}

/** The session owner is the device account. The PIN identifies the operator separately. */
export interface PinCloseScope {
  kind: 'pin';
  businessId: string;
  accountId: string;
  userId: string;
  posUserId: string;
  locationId: number;
  terminalId: number;
  sessionId: number;
}

export interface DeviceCloseScope {
  kind: 'device';
  businessId: string;
  accountId: string;
  sessionId: number;
  userId: null;
  posUserId: null;
  locationId: null;
  terminalId: null;
}

export type CloseScope = PinCloseScope | DeviceCloseScope;

function currentOperator(): Omit<PinCloseScope, 'sessionId'> | null {
  const { employee, isActive } = useEmployeeSessionStore.getState();
  const { userId: accountId, businessId } = useUserStore.getState();
  const { locationId, terminalId, businessId: terminalBusiness } = useTerminalContextStore.getState();
  if (
    !businessId || !accountId || !hasCloseAccount() || hasBusinessMismatch() ||
    !isActive || !employee?.operatorToken || !/^[1-9]\d*$/.test(employee.id) ||
    !/^[1-9]\d*$/.test(employee.posUserId) ||
    (pinSignInRemainingMs(employee, Date.now()) ?? 0) <= 0 ||
    terminalBusiness !== businessId || !locationId || !terminalId ||
    locationId !== employee.locationId
  ) return null;
  return { kind: 'pin', businessId, accountId, userId: employee.id, posUserId: employee.posUserId, locationId, terminalId };
}

export function activeCloseScope(): PinCloseScope | null {
  const operator = currentOperator();
  const sessionId = useRegisterSessionStore.getState().activeSession?.id;
  if (!operator || !sessionId || !Number.isSafeInteger(sessionId) || sessionId < 1) return null;
  return { ...operator, sessionId };
}

export function sameCloseOperator(scope: CloseScope): boolean {
  if (scope.kind === 'device') {
    return canCloseWithoutOperator() && scope.accountId === useUserStore.getState().userId &&
      scope.businessId === resolveTenantBusinessId() && scope.locationId === null &&
      scope.terminalId === null && scope.userId === null && scope.posUserId === null;
  }
  if (scope.kind !== 'pin') return false;
  const active = currentOperator();
  return active !== null &&
    active.businessId === scope.businessId && active.accountId === scope.accountId &&
    active.userId === scope.userId && active.posUserId === scope.posUserId &&
    active.locationId === scope.locationId && active.terminalId === scope.terminalId;
}

export function canRetryClose(scope: CloseScope): boolean {
  const active = useRegisterSessionStore.getState().activeSession;
  // A lost response can leave the original session closed on the server at restart.
  return Number.isSafeInteger(scope.sessionId) && scope.sessionId > 0 &&
    (!active || active.id === scope.sessionId) && sameCloseOperator(scope);
}

export function canCloseWithoutOperator(): boolean {
  const { employee, isActive } = useEmployeeSessionStore.getState();
  const { terminalId, locationId } = useTerminalContextStore.getState();
  return !employee && !isActive && !locationId && !terminalId &&
    useUserStore.getState().businessId === resolveTenantBusinessId() && hasCloseAccount() && !hasBusinessMismatch();
}

export function drawerOwner(): Omit<PinCloseScope, 'sessionId'> | Omit<DeviceCloseScope, 'sessionId'> | null {
  const operator = currentOperator();
  if (operator) return operator;
  const { businessId, userId: accountId } = useUserStore.getState();
  if (!businessId || !accountId || !canCloseWithoutOperator()) return null;
  return {
    kind: 'device', businessId, accountId,
    userId: null, posUserId: null, locationId: null, terminalId: null,
  };
}

export function trustedSessionId(): number | null {
  const { activeSession, status } = useRegisterSessionStore.getState();
  const scope = activeSession?.scope;
  return status === 'open' && scope && activeSession.id === scope.sessionId &&
    Number.isSafeInteger(scope.sessionId) && scope.sessionId > 0 && sameCloseOperator(scope)
    ? scope.sessionId : null;
}

export function ownsCashEntry(operator: PinCloseScope, entry: QueuedCashMovement): boolean {
  return entry.businessId === operator.businessId &&
    entry.locationId === operator.locationId && entry.payload.branch_id === operator.locationId &&
    entry.sessionId === operator.sessionId && entry.payload.session_id === operator.sessionId &&
    entry.userId === operator.userId && String(entry.payload.employee_id) === operator.userId &&
    (entry.payload.terminal_id == null || entry.payload.terminal_id === operator.terminalId);
}

/** A refused undo is for its cashier to put away, also once its register has closed. */
export function ownsRefusedUndo(operator: PinCloseScope, entry: QueuedCashMovement): boolean {
  return !!finalUndoRefusal(entry) && ownsCashEntry({ ...operator, sessionId: Number(entry.sessionId) }, entry);
}
