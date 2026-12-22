import { getTenantKey, readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import {
  getActiveLocationScope,
  withPersistenceSuppressed,
} from '../../shared/services/storage/posTenantStorage';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import {
  useRegisterSessionStore,
  type ActiveRegisterSession,
} from '../../shared/stores/registerSessionStore';
import { closeIdentity, sameCloseOperator, type CloseScope } from '../close-session/closeIdentity';

// An old tab may still persist its drawer snapshot. It cannot grant access
// by writing movements after a different tab has revoked this proof.
const ACCESS = 'pos-drawer-access';
const CASH = 'pos-drawer-cash-access';

function key(scope: CloseScope) {
  return { getScopeParts: () => [scope.accountId] };
}

function fingerprint(scope: CloseScope) {
  return JSON.stringify([
    scope.sessionId,
    scope.userId,
    scope.posUserId,
    scope.locationId,
    scope.terminalId,
  ]);
}

function current(scope: CloseScope) {
  const location = getActiveLocationScope();
  return sameCloseOperator(scope) && (location === null || location === scope.locationId);
}

export function canUseOffline(scope: CloseScope) {
  return current(scope) && readTenantItem(ACCESS, key(scope)) === fingerprint(scope);
}

export function rememberDrawer(scope: CloseScope) {
  if (!current(scope)) return;
  if (!canUseOffline(scope)) removeTenantItem(CASH, key(scope));
  writeTenantItem(ACCESS, fingerprint(scope), key(scope));
}

export function rememberCashAccess(scope: CloseScope, currency?: string) {
  if (!canUseOffline(scope)) return;
  if (currency) writeTenantItem(CASH, currency, key(scope));
  else removeTenantItem(CASH, key(scope));
}

export function readableCurrency(scope: CloseScope) {
  const currency = canUseOffline(scope) ? readTenantItem(CASH, key(scope)) : null;
  return currency && /^[A-Z]{3}$/.test(currency) ? currency : null;
}

export function forgetDrawer(scope: CloseScope | undefined) {
  if (!scope || !canUseOffline(scope)) return;
  removeTenantItem(ACCESS, key(scope));
  removeTenantItem(CASH, key(scope));
}

export function invalidateDrawer(origin: string, active: ActiveRegisterSession | null) {
  const scope = active?.scope;
  if (
    !scope ||
    scope.sessionId !== active.id ||
    origin !== closeIdentity() ||
    active !== useRegisterSessionStore.getState().activeSession ||
    !current(scope)
  )
    return;
  forgetDrawer(scope);
  const drawer = useCashDrawerStore.getState();
  if (drawer.sessionId === active.id && drawer.scope && current(drawer.scope)) {
    useCashDrawerStore.setState({ opened: false, cashReadable: false });
  }
  useRegisterSessionStore.getState().setStatus('unknown');
}

export function observeDrawerAccess(event: StorageEvent) {
  const active = useRegisterSessionStore.getState().activeSession;
  const scope = active?.scope;
  if (!scope || !current(scope)) return;
  // The other tab already committed its drawer. Revoke only this tab's view.
  withPersistenceSuppressed(() => {
    if (event.key === null || event.key === getTenantKey(ACCESS, [scope.accountId])) {
      if (!canUseOffline(scope)) invalidateDrawer(closeIdentity(), active);
    }
    if (event.key === null || event.key === getTenantKey(CASH, [scope.accountId])) {
      if (!readableCurrency(scope)) {
        useCashDrawerStore.setState({ cashReadable: false });
        useRegisterSessionStore.setState((state) => ({ cashRevision: state.cashRevision + 1 }));
      }
    }
  });
}
