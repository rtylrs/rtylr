import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { resolveTenantBusinessId } from '@voxire/api';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

interface RegisterTypeState {
  /** The business the choice belongs to. */
  businessId: string | null;
  /** The Register types the owner turned on, as the server last gave them. Null until read. */
  enabled: string[] | null;
}

interface RegisterTypeActions {
  /** Keeps a choice just read. An answer for a business the till has left is dropped. */
  keep: (businessId: string, enabled: string[]) => void;
}

export const useRegisterTypeStore = create<RegisterTypeState & RegisterTypeActions>()(
  persist(
    (set) => ({
      businessId: null,
      enabled: null,
      keep: (businessId, enabled) => {
        if (resolveTenantBusinessId() !== businessId) return;
        set({ businessId, enabled });
      },
    }),
    {
      name: 'pos-register-types',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: ({ businessId, enabled }) => ({ businessId, enabled }),
    }
  )
);
