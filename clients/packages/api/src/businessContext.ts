export const BUSINESS_ID_HEADER = 'X-Business-Id';
export const BUSINESS_MISMATCH_CODE = 'business_mismatch';
export const WORKSPACE_SESSION_CHANNEL = 'rtylr:workspace-session';
export const WORKSPACE_SESSION_EVENT_KEY = 'rtylr:workspace-session-event';

export type WorkspaceSessionEventKind = 'business_switched' | 'signed_out';

export interface WorkspaceSessionEvent {
  kind: WorkspaceSessionEventKind;
  nextBusinessId: string | null;
  at: number;
}

export interface BusinessMismatchDetail {
  reason: 'server_conflict' | 'token_refresh' | 'cookie_changed';
  expectedBusinessId?: string | null;
  actualBusinessId?: string | null;
}

type BusinessMismatchListener = (detail: BusinessMismatchDetail) => void;

/**
 * Extracts the positive integer `business_id` claim from a JWT payload without
 * verifying the signature. Returns null when the token or claim is absent or
 * malformed.
 */
export const readTokenBusinessId = (token: string | null | undefined): string | null => {
  if (!token) return null;
  const parts = token.split('.');
  if (parts.length < 2 || !parts[1]) return null;
  try {
    const base64 = parts[1].replace(/-/g, '+').replace(/_/g, '/');
    const padded = base64 + '='.repeat((4 - (base64.length % 4)) % 4);
    const decoded = atob(padded);
    const payload: unknown = JSON.parse(decoded);
    if (!payload || typeof payload !== 'object' || !('business_id' in payload)) return null;
    const raw = (payload as { business_id?: unknown }).business_id;
    if (typeof raw === 'number' && Number.isInteger(raw) && raw > 0) {
      return String(raw);
    }
    if (typeof raw === 'string') {
      const trimmed = raw.trim();
      if (/^[1-9]\d*$/.test(trimmed)) return trimmed;
    }
    return null;
  } catch {
    return null;
  }
};

/**
 * Returns true when two tokens carry different `business_id` claims (including
 * when only one carries a business id). Used to refuse replaying a failed
 * request under a different business after a token refresh.
 */
export const tokensHaveDifferentBusiness = (
  previousToken: string | null | undefined,
  nextToken: string | null | undefined
): boolean => {
  const previousBusinessId = readTokenBusinessId(previousToken);
  const nextBusinessId = readTokenBusinessId(nextToken);
  if (previousBusinessId === null && nextBusinessId === null) return false;
  return previousBusinessId !== nextBusinessId;
};

let pinnedBusinessId: string | null = null;
let lastMismatch: BusinessMismatchDetail | null = null;
const mismatchListeners = new Set<BusinessMismatchListener>();

/**
 * Captures the tab's business id once from the supplied token (or cookie
 * reader). Once latched to a positive business id, subsequent calls never
 * overwrite it so a stale tab continues announcing the business it actually
 * loaded until the page reloads.
 */
export function capturePinnedBusinessId(tokenOrReader?: string | null | (() => string | null)): string | null {
  if (pinnedBusinessId !== null) return pinnedBusinessId;
  const token = typeof tokenOrReader === 'function' ? tokenOrReader() : tokenOrReader;
  const parsed = readTokenBusinessId(token);
  if (parsed !== null) {
    pinnedBusinessId = parsed;
  }
  return pinnedBusinessId;
}

/** Returns the latched business id without mutating state. */
export function peekPinnedBusinessId(): string | null {
  return pinnedBusinessId;
}

export function isBusinessMismatchResponse(status: number | undefined, body: unknown): boolean {
  if (status !== 409) return false;
  if (!body || typeof body !== 'object') return false;
  return (body as { code?: unknown }).code === BUSINESS_MISMATCH_CODE;
}

export function hasBusinessMismatch(): boolean {
  return lastMismatch !== null;
}

export function notifyBusinessMismatch(detail: BusinessMismatchDetail): void {
  const first = lastMismatch === null;
  lastMismatch = detail;
  if (!first) return;
  for (const listener of mismatchListeners) {
    try {
      listener(detail);
    } catch {
      // Never let one subscriber break others.
    }
  }
}

export function onBusinessMismatch(listener: BusinessMismatchListener): () => void {
  mismatchListeners.add(listener);
  if (lastMismatch !== null) {
    try {
      listener(lastMismatch);
    } catch {
      // Ignore subscriber errors during initial replay.
    }
  }
  return () => {
    mismatchListeners.delete(listener);
  };
}

/** Test seam: reset latched business id and mismatch state between tests. */
export function resetBusinessContextForTests(): void {
  pinnedBusinessId = null;
  lastMismatch = null;
  mismatchListeners.clear();
}

/**
 * Pure device-level preferences that contain no business data and may survive
 * sign-out on a shared browser. Every other localStorage key is cleared on
 * sign-out so the next person on the browser starts clean.
 */
export const DEVICE_PREFERENCE_STORAGE_KEYS: ReadonlySet<string> = new Set([
  'portal-theme',
  'pos-theme',
  'rtylr-theme',
  'i18nextLng',
  'rtylr-lang',
  'rennili-language',
  'rtylr-consent',
  'rtylr_consent',
  'rtylr.pos.deviceId',
  'pos-legacy-quarantine-v1',
  'portal-sidebar-collapsed',
  'flow:filters:dim',
  WORKSPACE_SESSION_EVENT_KEY,
]);

/**
 * Notifies other open tabs on the same origin that this tab switched business
 * or signed out, using both BroadcastChannel and a localStorage signal key.
 */
export function broadcastWorkspaceSessionChange(
  kind: WorkspaceSessionEventKind,
  nextBusinessId?: string | null
): void {
  const payload: WorkspaceSessionEvent = {
    kind,
    nextBusinessId: nextBusinessId ?? null,
    at: Date.now(),
  };

  if (typeof BroadcastChannel !== 'undefined') {
    try {
      const channel = new BroadcastChannel(WORKSPACE_SESSION_CHANNEL);
      channel.postMessage(payload);
      channel.close();
    } catch {
      // BroadcastChannel unavailable in restricted environments; localStorage fallback below still runs.
    }
  }

  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(WORKSPACE_SESSION_EVENT_KEY, JSON.stringify(payload));
    } catch {
      // Ignore storage quota or private-mode failures.
    }
  }
}

/**
 * Removes every localStorage key that is not in the device-preference allow-list
 * and clears sessionStorage so no business data, drafts, filters, or timers
 * survive sign-out for the next person on the browser.
 */
export function clearBusinessStorageOnSignOut(
  local?: Pick<Storage, 'length' | 'key' | 'removeItem'>,
  session?: Pick<Storage, 'clear'>
): void {
  const localStore = local ?? (typeof window !== 'undefined' ? window.localStorage : null);
  if (localStore) {
    try {
      const keysToRemove: string[] = [];
      for (let i = 0; i < localStore.length; i += 1) {
        const key = localStore.key(i);
        if (key && !DEVICE_PREFERENCE_STORAGE_KEYS.has(key)) {
          keysToRemove.push(key);
        }
      }
      for (const key of keysToRemove) {
        localStore.removeItem(key);
      }
    } catch {
      // Ignore storage errors.
    }
  }

  const sessionStore = session ?? (typeof window !== 'undefined' ? window.sessionStorage : null);
  if (sessionStore) {
    try {
      sessionStore.clear();
    } catch {
      // Ignore storage errors.
    }
  }
}

function readCookieTokenRaw(): string | null {
  if (typeof document === 'undefined') return null;
  const match = document.cookie.match(/(?:^|;\s*)token=([^;]+)/);
  if (!match) return null;
  try {
    return decodeURIComponent(match[1]);
  } catch {
    return match[1];
  }
}

/**
 * Watches for a business switch or sign-out happening in another tab (via
 * BroadcastChannel, localStorage storage events, focus/visibility, and a light
 * cookie check) and raises the business mismatch prompt before this tab sends
 * any stale request.
 */
export function startWorkspaceSessionWatcher(options?: { pollIntervalMs?: number }): () => void {
  if (typeof window === 'undefined') return () => undefined;

  const pollIntervalMs = options?.pollIntervalMs ?? 2000;

  const checkCookie = (): void => {
    if (hasBusinessMismatch()) return;
    const expected = peekPinnedBusinessId();
    if (expected === null) return;
    const actual = readTokenBusinessId(readCookieTokenRaw());
    if (actual !== expected) {
      notifyBusinessMismatch({
        reason: 'cookie_changed',
        expectedBusinessId: expected,
        actualBusinessId: actual,
      });
    }
  };

  const handleSessionEvent = (raw: unknown): void => {
    if (hasBusinessMismatch()) return;
    const expected = peekPinnedBusinessId();
    if (expected === null) return;
    if (!raw || typeof raw !== 'object') {
      checkCookie();
      return;
    }
    const event = raw as Partial<WorkspaceSessionEvent>;
    if (event.kind === 'signed_out') {
      notifyBusinessMismatch({
        reason: 'cookie_changed',
        expectedBusinessId: expected,
        actualBusinessId: null,
      });
      return;
    }
    if (event.kind === 'business_switched' && event.nextBusinessId !== expected) {
      notifyBusinessMismatch({
        reason: 'cookie_changed',
        expectedBusinessId: expected,
        actualBusinessId: event.nextBusinessId ?? null,
      });
    }
  };

  let channel: BroadcastChannel | null = null;
  if (typeof BroadcastChannel !== 'undefined') {
    try {
      channel = new BroadcastChannel(WORKSPACE_SESSION_CHANNEL);
      channel.onmessage = (msg: MessageEvent) => {
        handleSessionEvent(msg.data);
      };
    } catch {
      channel = null;
    }
  }

  const onStorage = (event: StorageEvent): void => {
    if (event.key === WORKSPACE_SESSION_EVENT_KEY && event.newValue) {
      try {
        handleSessionEvent(JSON.parse(event.newValue));
        return;
      } catch {
        // Fall through to cookie check.
      }
    }
    checkCookie();
  };

  const onVisibility = (): void => {
    if (typeof document === 'undefined' || document.visibilityState === 'visible') {
      checkCookie();
    }
  };

  window.addEventListener('storage', onStorage);
  window.addEventListener('focus', checkCookie);
  document.addEventListener('visibilitychange', onVisibility);
  const timer = window.setInterval(checkCookie, pollIntervalMs);

  return () => {
    window.removeEventListener('storage', onStorage);
    window.removeEventListener('focus', checkCookie);
    document.removeEventListener('visibilitychange', onVisibility);
    window.clearInterval(timer);
    if (channel) {
      try {
        channel.close();
      } catch {
        // Ignore close errors.
      }
    }
  };
}
