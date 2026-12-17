import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { resolveTenantBusinessId } from '@voxire/api';
import type { ReasonList } from '@voxire/voxie/pos/reason/v1/types';
import type { ReasonKind } from '../services/reasons/reasonChoice';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

interface ReasonListState {
  /** The business the lists belong to. */
  businessId: string | null;
  /** Each list as the server last gave it, so an offline till still offers the owner's reasons. */
  lists: Partial<Record<ReasonKind, ReasonList>>;
}

interface ReasonListActions {
  /** Keeps a list just read. An answer for a business the till has left is dropped. */
  keep: (businessId: string, kind: ReasonKind, list: ReasonList) => void;
}

export const useReasonListStore = create<ReasonListState & ReasonListActions>()(
  persist(
    (set) => ({
      businessId: null,
      lists: {},
      keep: (businessId, kind, list) => {
        if (resolveTenantBusinessId() !== businessId) return;
        set((state) => ({
          businessId,
          lists: { ...(state.businessId === businessId ? state.lists : {}), [kind]: list },
        }));
      },
    }),
    {
      name: 'pos-reason-lists',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: ({ businessId, lists }) => ({ businessId, lists }),
    }
  )
);
