import { canUseOffline, forgetDrawer, readableCurrency, rememberDrawer } from './drawerAccess';
import { getActiveLocationScope } from '../../shared/services/storage/posTenantStorage';
import { getHydratedBusinessId } from '../../shared/services/storage/tenantHydration';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import {
  closeIdentity,
  drawerOwner,
  sameCloseOperator,
  subscribeCloseIdentity,
  type CloseScope,
} from '../close-session/closeIdentity';
import {
  CloseIdentityError,
  hasUnresolvedClose,
  lostDrawerConnection,
  readCurrentSession,
  recordDrawerDiscovery,
} from '../close-session/closeSessionWorkflow';

let latest = 0;

/** A new open or probe supersedes an older probe even for the same account. */
export function beginRegisterRequest() {
  const request = ++latest;
  const origin = closeIdentity();
  const owner = drawerOwner();
  const before = useRegisterSessionStore.getState();
  const stop = subscribeCloseIdentity();
  const current = () => {
    const now = useRegisterSessionStore.getState();
    return (
      request === latest &&
      origin === closeIdentity() &&
      before.activeSession === now.activeSession &&
      before.status === now.status &&
      before.submittingOrigin === now.submittingOrigin
    );
  };
  return { owner, current, stop };
}

function sameDrawer(scope: CloseScope | undefined, next: CloseScope) {
  return (
    scope?.sessionId === next.sessionId &&
    scope.businessId === next.businessId &&
    scope.accountId === next.accountId &&
    scope.locationId === next.locationId
  );
}

/** Only an acknowledged open supplies a new float. Discovery supplies the drawer and when it was opened. */
export function adoptDrawer(
  scope: CloseScope,
  newFloat?: number,
  offline = false,
  foundOpenedAt?: string
) {
  if (!sameCloseOperator(scope)) throw new CloseIdentityError();
  const id = scope.sessionId;
  const drawer = useCashDrawerStore.getState();
  const active = useRegisterSessionStore.getState().activeSession;
  const legacy =
    !drawer.scope &&
    scope.locationId !== null &&
    getHydratedBusinessId() === scope.businessId &&
    getActiveLocationScope() === scope.locationId;
  const saved =
    newFloat == null && drawer.sessionId === id && (legacy || sameDrawer(drawer.scope, scope));
  const known =
    active?.id === id && (sameDrawer(active.scope, scope) || (!active.scope && saved && legacy))
      ? active
      : null;
  const openingFloat = newFloat ?? (saved ? drawer.openingFloat : null) ?? known?.openingFloat ?? null;
  const openedAt =
    newFloat != null
      ? new Date().toISOString()
      : ((saved ? drawer.openedAt : undefined) ?? known?.openedAt ?? foundOpenedAt);
  const sameOperator = saved && drawer.scope && sameCloseOperator(drawer.scope);
  const outstanding = hasUnresolvedClose(id);
  if (outstanding) forgetDrawer(scope);
  else if (!offline) {
    rememberDrawer(scope);
    recordDrawerDiscovery();
  }
  const drawerCurrency = sameOperator ? readableCurrency(scope) : null;
  useTillCurrencyStore.setState({ drawerCurrency });
  useCashDrawerStore.setState({
    sessionId: id,
    scope,
    openingFloat,
    openedAt,
    opened: !outstanding,
    movements: saved ? drawer.movements : [],
    cashReadable: Boolean(drawerCurrency && drawer.cashReadable),
  });
  // A focus check on the same open drawer must not interrupt a pending order.
  if (
    !outstanding &&
    sameOperator &&
    drawer.opened &&
    useRegisterSessionStore.getState().status === 'open' &&
    known?.scope &&
    sameCloseOperator(known.scope) &&
    known.openingFloat === openingFloat &&
    // An opening time learned now is kept with the drawer above.
    (known.openedAt === undefined || known.openedAt === openedAt)
  ) return;
  useRegisterSessionStore.getState().setActiveSession({ id, scope, openingFloat, openedAt });
}

/** Stops selling on this till; `openElsewhere` is the location where the drawer is open, when that is why. */
export function blockDrawer(openElsewhere: number | null = null) {
  forgetDrawer(useCashDrawerStore.getState().scope);
  useCashDrawerStore.setState({ opened: false, cashReadable: false });
  useRegisterSessionStore.setState({ status: 'unknown', activeSession: null, openElsewhere });
}

export async function discoverRegister(mounted: () => boolean) {
  const { owner, current, stop } = beginRegisterRequest();
  try {
    if (!owner) {
      blockDrawer();
      return;
    }
    const session = await readCurrentSession();
    if (!current() || !mounted()) return;
    if (!drawerOwner()) {
      blockDrawer();
    } else if (!session) {
      forgetDrawer(useCashDrawerStore.getState().scope);
      useCashDrawerStore.getState().closeDrawer();
      useRegisterSessionStore.getState().setStatus('none');
    } else if (session.locationId === owner.locationId) {
      adoptDrawer({ ...owner, sessionId: session.id }, undefined, false, session.openedAt);
    } else {
      blockDrawer(session.locationId);
    }
  } catch (error) {
    if (!current() || !mounted()) return;
    const { sessionId, scope, opened } = useCashDrawerStore.getState();
    const active = useRegisterSessionStore.getState().activeSession;
    if (
      lostDrawerConnection(error) &&
      opened &&
      scope &&
      scope.sessionId === sessionId &&
      Number.isSafeInteger(sessionId) &&
      scope.sessionId > 0 &&
      canUseOffline(scope) &&
      (!active || active.id === sessionId)
    ) {
      adoptDrawer(scope, undefined, true);
    } else {
      blockDrawer();
    }
  } finally {
    stop();
  }
}
