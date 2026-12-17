import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { posBusinessStorage } from '../shared/services/storage/posTenantStorage';
import type { OfflineQueuedOrder } from '../shared/types/pos';

interface OlderQueue {
  queue: OfflineQueuedOrder[];
  online: boolean;
  setOnline: (online: boolean) => void;
  add: (sale: OfflineQueuedOrder) => void;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  clear: () => void;
}

/**
 * The sales queue as 9.8.0 to 9.8.4 keep it in an open tab: its own copy, and
 * every change stores that copy whole.
 */
export async function openOlderTab() {
  const older = create<OlderQueue>()(
    persist(
      (set) => ({
        queue: [],
        online: true,
        setOnline: (online) => set({ online }),
        add: (sale) => set((s) => ({ queue: [...s.queue, sale] })),
        retry: (id) =>
          set((s) => ({ queue: s.queue.map((q) => (q.id === id ? { ...q, status: 'syncing' as const } : q)) })),
        markSynced: (id) => set((s) => ({ queue: s.queue.filter((q) => q.id !== id) })),
        clear: () => set({ queue: [] }),
      }),
      {
        name: 'pos-offline-queue',
        storage: posBusinessStorage,
        skipHydration: true,
        partialize: (state) => ({ queue: state.queue }),
      }
    )
  );
  await older.persist.rehydrate();
  return older;
}
