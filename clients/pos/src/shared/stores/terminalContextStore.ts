import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { posBusinessStorage, setActiveLocationScope } from '../services/storage/posTenantStorage';

interface TerminalContextState {
  businessId: string | null;
  locationId: number | null;
  terminalId: number | null;
}

interface TerminalContextActions {
  setTerminalContext: (locationId: number, terminalId: number, businessId?: string | null) => void;
  syncBusinessContext: (businessId: string | null) => boolean;
  clearTerminalContext: () => void;
}

function normalizeId(id: number): number | null {
  if (!Number.isFinite(id) || id <= 0) return null;
  return Math.floor(id);
}

function normalizeBusinessId(id: string | null | undefined): string | null {
  return typeof id === 'string' && id.trim() ? id.trim() : null;
}

export const useTerminalContextStore = create<TerminalContextState & TerminalContextActions>()(
  persist(
    (set, get) => ({
      businessId: null,
      locationId: null,
      terminalId: null,
      setTerminalContext: (locationId, terminalId, businessId) => {
        const normalizedLocationId = normalizeId(locationId);
        const normalizedTerminalId = normalizeId(terminalId);
        const nextBusinessId =
          businessId === undefined ? get().businessId : normalizeBusinessId(businessId);
        if (!normalizedLocationId || !normalizedTerminalId) {
          setActiveLocationScope(null);
          set({ businessId: nextBusinessId, locationId: null, terminalId: null });
          return;
        }
        setActiveLocationScope(normalizedLocationId);
        set({
          businessId: nextBusinessId,
          locationId: normalizedLocationId,
          terminalId: normalizedTerminalId,
        });
      },
      // Reset saved terminal context whenever the stored business is missing or
      // differs from the active workspace (a null stored business is treated as
      // a change, never as a match).
      syncBusinessContext: (businessId) => {
        const normalized = normalizeBusinessId(businessId);
        if (!normalized) return false;
        const current = get();
        if (current.businessId !== normalized) {
          setActiveLocationScope(null);
          set({ businessId: normalized, locationId: null, terminalId: null });
          return true;
        }
        return false;
      },
      clearTerminalContext: () => {
        setActiveLocationScope(null);
        set({ locationId: null, terminalId: null });
      },
    }),
    {
      name: 'pos-terminal-context',
      storage: posBusinessStorage,
      skipHydration: true,
      onRehydrateStorage: () => (state) => {
        setActiveLocationScope(state?.locationId ?? null);
      },
    }
  )
);
