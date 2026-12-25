import {
  hasBusinessMismatch,
  peekPinnedBusinessId,
  readTokenBusinessId,
} from './businessContext';

export interface TenantStateStorage {
  getItem: (name: string) => string | null;
  setItem: (name: string, value: string) => void;
  removeItem: (name: string) => void;
}

export interface TenantStorageOptions {
  /**
   * Optional additional scope segments (for example `[locationId]`). If any
   * segment is null, undefined, or empty, storage access is skipped rather
   * than falling back to a broader or unkeyed key.
   */
  getScopeParts?: () => ReadonlyArray<string | number | null | undefined>;
  /** Refuse access if this operation started under a different business. */
  expectedBusinessId?: string;
  /** Throw a caller-specific error when storage cannot be used. A missing item still reads as null. */
  onUnavailable?: () => never;
  /** Override backing Storage (defaults to window.localStorage). */
  storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
}

/**
 * Reads the JWT stored in the `token` cookie without touching any persisted
 * client store.
 */
export function readTokenFromCookie(): string | null {
  if (typeof document === 'undefined') return null;
  const match = document.cookie.match(/(?:^|;\s*)token=([^;]+)/);
  if (!match) return null;
  let token: string;
  try {
    token = decodeURIComponent(match[1]);
  } catch {
    token = match[1];
  }
  if (!token || token.split('.').length !== 3) return null;
  return token;
}

/**
 * Resolves the active business id strictly from the JWT cookie and the tab's
 * latched business context. Returns null whenever the business cannot be
 * determined safely (no token, mismatch flag set, or cookie disagrees with the
 * latched tab business).
 */
export function resolveTenantBusinessId(): string | null {
  if (hasBusinessMismatch()) return null;
  const cookieBusinessId = readTokenBusinessId(readTokenFromCookie());
  if (!cookieBusinessId) return null;
  const pinned = peekPinnedBusinessId();
  if (pinned !== null && pinned !== cookieBusinessId) return null;
  return cookieBusinessId;
}

function normalizeScopePart(part: string | number | null | undefined): string | null {
  if (part === null || part === undefined) return null;
  if (typeof part === 'number') {
    if (!Number.isFinite(part) || part <= 0) return null;
    return String(Math.floor(part));
  }
  const trimmed = part.trim();
  return trimmed ? trimmed : null;
}

/**
 * Builds a tenant-scoped storage key (`${baseKey}:${businessId}` or
 * `${baseKey}:${businessId}:${scopeParts...}`). Returns null when the active
 * business or any required scope segment is unknown; never falls back to the
 * unkeyed base key.
 */
export function getTenantKey(
  baseKey: string,
  scopeParts?: ReadonlyArray<string | number | null | undefined>,
  expectedBusinessId?: string
): string | null {
  const trimmedBase = baseKey.trim();
  if (!trimmedBase) return null;
  const businessId = resolveTenantBusinessId();
  if (!businessId || (expectedBusinessId !== undefined && businessId !== expectedBusinessId)) return null;
  if (!scopeParts || scopeParts.length === 0) {
    return `${trimmedBase}:${businessId}`;
  }
  const normalizedParts: string[] = [];
  for (const part of scopeParts) {
    const normalized = normalizeScopePart(part);
    if (!normalized) return null;
    normalizedParts.push(normalized);
  }
  return `${trimmedBase}:${businessId}:${normalizedParts.join(':')}`;
}

function resolveBackingStorage(
  override?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
): Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null {
  if (override) return override;
  if (typeof window === 'undefined') return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

/**
 * Storage adapter compatible with Zustand `createJSONStorage`. Refuses to read
 * or write whenever the active token business (or optional scope parts) is
 * unknown or in conflict.
 */
export function createTenantStateStorage(options?: TenantStorageOptions): TenantStateStorage {
  function access<T>(
    name: string,
    fallback: T,
    operation: (store: NonNullable<TenantStorageOptions['storage']>, key: string) => T
  ): T {
    const key = getTenantKey(name, options?.getScopeParts?.(), options?.expectedBusinessId);
    const store = key && resolveBackingStorage(options?.storage);
    if (key && store) {
      try {
        return operation(store, key);
      } catch {
        // Optional storage tolerates browser privacy restrictions and quota errors.
      }
    }
    options?.onUnavailable?.();
    return fallback;
  }

  return {
    getItem: (name) => access(name, null, (store, key) => store.getItem(key)),
    setItem: (name, value) => access(name, undefined, (store, key) => store.setItem(key, value)),
    removeItem: (name) => access(name, undefined, (store, key) => store.removeItem(key)),
  };
}

export function readTenantItem(
  baseKey: string,
  options?: TenantStorageOptions
): string | null {
  return createTenantStateStorage(options).getItem(baseKey);
}

export function writeTenantItem(
  baseKey: string,
  value: string,
  options?: TenantStorageOptions
): void {
  createTenantStateStorage(options).setItem(baseKey, value);
}

export function removeTenantItem(
  baseKey: string,
  options?: TenantStorageOptions
): void {
  createTenantStateStorage(options).removeItem(baseKey);
}
