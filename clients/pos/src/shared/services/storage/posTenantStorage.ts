import { createJSONStorage } from 'zustand/middleware';
import { createTenantStateStorage, type TenantStateStorage } from '@voxire/api';

let activeLocationScopeId: number | null = null;
let persistenceSuppressed = false;

export function setActiveLocationScope(locationId: number | null | undefined): void {
  if (typeof locationId === 'number' && Number.isFinite(locationId) && locationId > 0) {
    activeLocationScopeId = Math.floor(locationId);
    return;
  }
  activeLocationScopeId = null;
}

export function getActiveLocationScope(): number | null {
  return activeLocationScopeId;
}

/**
 * Runs an in-memory store reset without writing the cleared state back to
 * localStorage (used right before rehydrating another business or location).
 */
export function withPersistenceSuppressed<T>(fn: () => T): T {
  const prev = persistenceSuppressed;
  persistenceSuppressed = true;
  try {
    return fn();
  } finally {
    persistenceSuppressed = prev;
  }
}

/** Whether a store is being changed in memory only, see `withPersistenceSuppressed`. */
export function isPersistenceSuppressed(): boolean {
  return persistenceSuppressed;
}

function wrapWithSuppression(inner: TenantStateStorage): TenantStateStorage {
  return {
    getItem: (name) => inner.getItem(name),
    setItem: (name, value) => {
      if (persistenceSuppressed) return;
      inner.setItem(name, value);
    },
    removeItem: (name) => {
      if (persistenceSuppressed) return;
      inner.removeItem(name);
    },
  };
}

/** Storage keyed by the active JWT's business id. Refuses read/write when unknown. */
export const posBusinessStorage = createJSONStorage(() =>
  wrapWithSuppression(createTenantStateStorage())
);

/** Storage keyed by `(businessId, locationId)`. Refuses read/write when either is unknown. */
export const posLocationStorage = createJSONStorage(() =>
  wrapWithSuppression(
    createTenantStateStorage({
      getScopeParts: () => [activeLocationScopeId],
    })
  )
);
