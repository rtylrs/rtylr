import { create } from 'zustand';
import { persist } from 'zustand/middleware';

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
          set({ businessId: nextBusinessId, locationId: null, terminalId: null });
          return;
        }
        set({
          businessId: nextBusinessId,
          locationId: normalizedLocationId,
          terminalId: normalizedTerminalId,
        });
      },
      // Reset saved terminal context when the user switches to a different workspace.
      syncBusinessContext: (businessId) => {
        const normalized = normalizeBusinessId(businessId);
        if (!normalized) return false;
        const current = get();
        if (current.businessId && current.businessId !== normalized) {
          set({ businessId: normalized, locationId: null, terminalId: null });
          return true;
        }
        if (current.businessId !== normalized) {
          set({ businessId: normalized });
        }
        return false;
      },
      clearTerminalContext: () => set({ locationId: null, terminalId: null }),
    }),
    { name: 'pos-terminal-context' }
  )
);
