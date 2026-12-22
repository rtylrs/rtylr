import {
  onBusinessMismatch,
  readTokenFromCookie,
  readTokenUserId,
  resolveTenantBusinessId,
} from '@voxire/api';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useUserStore } from '../../shared/stores/userStore';

let lastIdentity: string | undefined;
let revision = 0;

// Keep the device account and PIN employee distinct. A token refresh for
// the same person must not discard a count in progress.
export function closeIdentity(): string {
  const { userId, businessId } = useUserStore.getState();
  const { employee } = useEmployeeSessionStore.getState();
  const terminal = useTerminalContextStore.getState();
  const identity = JSON.stringify([
    resolveTenantBusinessId(),
    readTokenUserId(readTokenFromCookie()),
    businessId,
    userId,
    terminal.businessId,
    terminal.locationId,
    terminal.terminalId,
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
