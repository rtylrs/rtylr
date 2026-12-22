import { getTenantKey, readTenantItem, removeTenantItem, resolveTenantBusinessId, writeTenantItem } from '@voxire/api';

// All operators of the same drawer share a revision. It contains no amounts or identities.
const MOVEMENT = 'pos-drawer-movement';
const options = (sessionId: number) => ({ getScopeParts: () => [sessionId] });

function replaceRevision(sessionId: number) {
  const token = crypto.randomUUID();
  const key = options(sessionId);
  writeTenantItem(MOVEMENT, token, key);
  if (readTenantItem(MOVEMENT, key) === token) return token;
  // Full storage must not leave an older review looking current.
  removeTenantItem(MOVEMENT, key);
  return null;
}

export function drawerMovement(sessionId: number) {
  return readTenantItem(MOVEMENT, options(sessionId)) ?? replaceRevision(sessionId);
}

/** Call in the send turn immediately before a movement or sale can affect the drawer. */
export function markDrawerMovement(businessId: string | null | undefined, sessionId: number) {
  if (!businessId || businessId !== resolveTenantBusinessId() || !Number.isSafeInteger(sessionId) || sessionId <= 0)
    return false;
  const recorded = replaceRevision(sessionId);
  window.dispatchEvent(new CustomEvent(MOVEMENT, { detail: getTenantKey(MOVEMENT, [sessionId]) }));
  return recorded !== null && businessId === resolveTenantBusinessId() &&
    readTenantItem(MOVEMENT, options(sessionId)) === recorded;
}

// Older queues may only have the drawer recorded on the request.
export function queuedDrawerId(recorded: number | null | undefined, payload: number | string | null | undefined) {
  const requested = Number(payload ?? 0);
  if (!Number.isSafeInteger(requested) || requested < 0 || (recorded && requested && recorded !== requested))
    return NaN;
  return recorded || requested;
}

export function observeDrawerMovement(sessionId: number, changed: () => void) {
  const key = getTenantKey(MOVEMENT, [sessionId]);
  const storage = (event: StorageEvent) => {
    if (event.key === null || event.key === key) changed();
  };
  const local = (event: Event) => {
    if (event instanceof CustomEvent && event.detail === key) changed();
  };
  window.addEventListener('storage', storage);
  window.addEventListener(MOVEMENT, local);
  return () => {
    window.removeEventListener('storage', storage);
    window.removeEventListener(MOVEMENT, local);
  };
}
