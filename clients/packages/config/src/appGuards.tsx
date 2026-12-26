import React, { useEffect, useState } from 'react';
import { FLAG_KEYS, FLAG_PROD_DEFAULTS, FLAG_ENV_OVERRIDES, type FlagKey } from './flags';
import { resolveApiBase } from './serviceUrls';

/**
 * Client-side feature-flag resolver.
 *
 * Order:
 *   1. Server-side Super-Admin flag (authoritative platform kill-switch
 *      matching the backend): `POST /hub/feature/v1/features/me` for a
 *      signed-in user, so flags turned on for their business or for them
 *      apply, otherwise `POST /hub/feature/v1/features`
 *   2. VITE_APP_*_ENABLED env var from the build
 *   3. Hard-coded prod default.
 *
 * The server flags load asynchronously on browser mount; `useFeatureFlag`
 * falls through to env/default immediately and re-evaluates as soon as they
 * arrive.
 */

// Local env accessor - keeps consumers' tsconfigs free of a
// `vite/client` dependency for what is just an optional lookup.
const viteEnv = (import.meta as unknown as { env?: Record<string, string | undefined> }).env ?? {};

let serverFlags: Record<string, boolean> | null = null;
// Scope of the pending read and its flags. Never retain credentials or session objects.
let serverFlagsOwner: string | null = null;
// A public rollout cannot establish eligibility for a signed-in Flow user.
const closedFlowFlags = {
  [FLAG_KEYS.APP_FLOW_LABEL_CREATE]: false,
  [FLAG_KEYS.APP_FLOW_PREVIEWS]: false,
  [FLAG_KEYS.APP_FLOW_RELEASES]: false,
  [FLAG_KEYS.APP_FLOW_CHANGELOG]: false,
};
let serverFlagsPromise: Promise<void> | null = null;
const serverFlagListeners = new Set<() => void>();

/**
 * How flags are read for the signed-in user. `@voxire/api` registers it, since
 * it holds the session; this package cannot depend on it.
 */
export interface ServerFlagSource {
  /** Sends a request as the signed-in user. */
  fetch: typeof fetch;
  /** Whether a user is signed in. */
  signedIn: () => boolean;
  /**
   * The person and business signed in, or null if unknown. The last known flags
   * outlive a failed read only while this stays the same.
   */
  owner?: () => string | null;
}

let serverFlagSource: ServerFlagSource | null = null;
// Each read takes the next number and keeps its result only if no newer read
// has started, so a slow earlier read never replaces a later one.
let serverFlagsGeneration = 0;
// The fetch a caller passed to the last read, so a read started by
// refreshServerFlags goes the same way. Unset, each read uses the global fetch.
let lastPublicFetch: typeof fetch | undefined;

function notifyServerFlagListeners(): void {
  serverFlagListeners.forEach((cb) => {
    try {
      cb();
    } catch {
      // Ignore individual subscriber errors.
    }
  });
}

function isTestRuntime(): boolean {
  return viteEnv.MODE === 'test' || Boolean(viteEnv.VITEST);
}

/** Drop the previous user's flags and invalidate pending reads before redirecting. */
export function clearServerFlags(): void {
  serverFlagsGeneration++;
  serverFlagsPromise = null;
  serverFlags = null;
  serverFlagsOwner = null;
  lastPublicFetch = undefined;
  notifyServerFlagListeners();
}

/**
 * Reads the flags again if they were read already, such as after the session
 * renewed an expired token: the read at load may have fallen back to the
 * public flags. A tab keeps one business until it reloads, so otherwise one
 * read per page load is enough.
 */
export function refreshServerFlags(): void {
  if (serverFlagsPromise === null) return;
  serverFlagsPromise = null;
  serverFlagsGeneration++;
  void hydrateServerFlags(lastPublicFetch);
}

/** Registers how flags are read for the signed-in user. */
export function setServerFlagSource(source: ServerFlagSource | null): void {
  serverFlagSource = source;
  refreshServerFlags();
}

async function readFlags(fetchImpl: typeof fetch, endpoint: string, body: unknown): Promise<Record<string, boolean> | null> {
  const res = await fetchImpl(endpoint, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!res.ok) return null;
  const payload = (await res.json()) as {
    features?: Record<string, { enabled?: unknown } | undefined>;
  };
  const raw = payload?.features;
  if (!raw || typeof raw !== 'object') return null;
  const resolved: Record<string, boolean> = {};
  for (const [key, entry] of Object.entries(raw)) {
    if (entry && typeof entry.enabled === 'boolean') {
      resolved[key] = entry.enabled;
    }
  }
  return resolved;
}

/**
 * Fetches Super-Admin feature flags once per page load and notifies all
 * mounted `useFeatureFlag` subscribers: the signed-in user's flags when a
 * source is registered, otherwise, or if that read fails, the public ones.
 * Fails open silently if offline or unreachable.
 */
export function hydrateServerFlags(customFetch?: typeof fetch): Promise<void> {
  const source = serverFlagSource;
  const signedIn = source?.signedIn() ?? false;
  const owner = signedIn ? (source?.owner?.() ?? null) : null;
  if (signedIn && !owner) {
    serverFlagsGeneration++;
    serverFlagsOwner = null;
    serverFlags = closedFlowFlags;
    lastPublicFetch = customFetch;
    serverFlagsPromise = Promise.resolve();
    notifyServerFlagListeners();
    return serverFlagsPromise;
  }
  if (owner !== serverFlagsOwner || serverFlags === closedFlowFlags) clearServerFlags();
  if (serverFlagsPromise) return serverFlagsPromise;
  const fetchImpl = customFetch ?? (typeof globalThis.fetch === 'function' ? globalThis.fetch : undefined);
  if (!fetchImpl) return Promise.resolve();
  lastPublicFetch = customFetch;

  const base = resolveApiBase();
  const generation = ++serverFlagsGeneration;
  serverFlagsOwner = owner;
  const readPublic = () =>
    readFlags(fetchImpl, `${base}/hub/feature/v1/features`, { subject: 'web', attributes: {} });
  const resolveSession = async () => {
    if (!source || !signedIn) return readPublic();
    const mine = await readFlags(source.fetch, `${base}/hub/feature/v1/features/me`, {
      attributes: {},
    }).catch(() => null);
    if (mine !== null) return mine;
    const fallback = await readPublic().catch(() => null);
    return { ...(fallback ?? serverFlags), ...closedFlowFlags };
  };

  serverFlagsPromise = resolveSession()
    .then((resolved) => {
      if (generation !== serverFlagsGeneration) return;
      if ((source?.signedIn() ?? false) !== signedIn || (signedIn && source?.owner?.() !== owner)) {
        clearServerFlags();
        return;
      }
      if (resolved === null) return;
      serverFlags = resolved;
      notifyServerFlagListeners();
    })
    .catch(() => {
      // Fail open on network/parse errors so offline/degraded API never breaks UI.
    });
  return serverFlagsPromise;
}

export function resetServerFlagsForTest(): void {
  serverFlags = null;
  serverFlagsOwner = null;
  serverFlagsPromise = null;
  serverFlagSource = null;
  serverFlagsGeneration = 0;
  lastPublicFetch = undefined;
}

function readServerFlag(flag: FlagKey): boolean | null {
  if (serverFlags !== null && typeof serverFlags[flag] === 'boolean') {
    return serverFlags[flag];
  }
  return null;
}

function readEnvOverride(flag: FlagKey): boolean | null {
  const envName = FLAG_ENV_OVERRIDES[flag];
  if (!envName) return null;
  const raw = viteEnv[envName];
  if (raw === '1' || raw === 'true') return true;
  if (raw === '0' || raw === 'false') return false;
  return null;
}

export function resolveFlag(flag: FlagKey): boolean {
  const server = readServerFlag(flag);
  if (server !== null) return server;
  const env = readEnvOverride(flag);
  if (env !== null) return env;
  return FLAG_PROD_DEFAULTS[flag];
}

/**
 * React hook - re-renders when Super-Admin server flags report new
 * values. Use this inside components. For route-level gating prefer
 * `<AppFlagGuard>` below, which handles the fallback UI.
 */
export function useFeatureFlag(flag: FlagKey): boolean {
  const [enabled, setEnabled] = useState<boolean>(() => resolveFlag(flag));

  useEffect(() => {
    setEnabled(resolveFlag(flag));
    const onUpdate = () => setEnabled(resolveFlag(flag));
    serverFlagListeners.add(onUpdate);
    if (typeof window !== 'undefined' && !isTestRuntime()) {
      void hydrateServerFlags();
    }
    return () => {
      serverFlagListeners.delete(onUpdate);
    };
  }, [flag]);

  return enabled;
}

interface AppFlagGuardProps {
  flag: FlagKey;
  children: React.ReactNode;
  /**
   * Shown when the flag evaluates to false. Defaults to a simple
   * "Coming soon" screen. Pass `null` to render nothing (useful for
   * sub-feature gates that should just hide a button).
   */
  fallback?: React.ReactNode;
}

const DEFAULT_FALLBACK: React.ReactNode = (
  <div
    style={{
      display: 'flex',
      minHeight: '60vh',
      alignItems: 'center',
      justifyContent: 'center',
      textAlign: 'center',
      padding: '48px 24px',
      fontFamily: 'system-ui, -apple-system, sans-serif',
      color: '#333',
    }}
  >
    <div>
      <h1 style={{ fontSize: '1.5rem', fontWeight: 600, marginBottom: 12 }}>Coming soon</h1>
      <p style={{ color: '#6b6b6b', fontSize: '0.95rem', maxWidth: 420 }}>
        This rtylr app isn&rsquo;t live yet. We&rsquo;ll light it up the moment it passes our own
        launch gate.
      </p>
    </div>
  </div>
);

/**
 * Gate a whole app (or a whole route subtree) behind a flag. Wrap
 * the app's top-level routes in this - typical usage in `App.tsx`:
 *
 * ```tsx
 * import { AppFlagGuard, FLAG_KEYS } from '@voxire/config';
 *
 * const App = () => (
 *   <AppFlagGuard flag={FLAG_KEYS.APP_ERP}>
 *     <Routes>...</Routes>
 *   </AppFlagGuard>
 * );
 * ```
 */
export const AppFlagGuard: React.FC<AppFlagGuardProps> = ({
  flag,
  children,
  fallback = DEFAULT_FALLBACK,
}): React.JSX.Element => {
  const enabled = useFeatureFlag(flag);
  if (!enabled) return <>{fallback}</>;
  return <>{children}</>;
};
