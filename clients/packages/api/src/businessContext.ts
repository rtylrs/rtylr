export const BUSINESS_ID_HEADER = 'X-Business-Id';
export const BUSINESS_MISMATCH_CODE = 'business_mismatch';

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
