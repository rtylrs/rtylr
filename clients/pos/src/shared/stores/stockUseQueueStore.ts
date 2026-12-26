import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import type { WasteStockRequest } from '@voxire/voxie/pos/stock/v1/types';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { posBusinessStorage } from '../services/storage/posTenantStorage';
import type { FailedTries } from '../types/pos';

/** Waste, a staff meal or stock used in service that the server does not have yet. */
export interface QueuedStockUse extends Partial<FailedTries> {
  /** The entry's client key: the server records one key once, however often it is sent. */
  id: string;
  businessId: string;
  /** The PIN sign-in the entry was made under, so it is recorded under that employee. */
  operatorToken: string | null;
  request: WasteStockRequest;
  /** What the queue screen shows of it. */
  productName: string;
  unit: string;
  staffName?: string;
  /** The employee who made it. Only they or a manager may discard it. */
  employeeId?: string;
  cashierName?: string;
  queuedAt: string;
  retries: number;
  status: 'pending' | 'syncing' | 'failed';
  lastError?: string;
  /** It kept failing without a clear answer, so the server may have it. */
  unanswered?: boolean;
}

/**
 * An entry somebody discarded, until the History has it. It keeps the entry's
 * own id, so one entry is discarded once.
 */
export interface DiscardedStockUse {
  id: string;
  businessId: string;
  /** When Discard was pressed. */
  queuedAt: string;
  /** The PIN sign-in of who pressed it. */
  operatorToken: string | null;
  entry: Pick<QueuedStockUse, 'request' | 'operatorToken' | 'cashierName' | 'lastError'>;
}

export type NewStockUse = Pick<
  QueuedStockUse,
  | 'businessId'
  | 'operatorToken'
  | 'request'
  | 'productName'
  | 'unit'
  | 'staffName'
  | 'employeeId'
  | 'cashierName'
> & { request: { clientKey: string } };

interface StockUseQueueState {
  queue: QueuedStockUse[];
  discards: DiscardedStockUse[];
}

interface StockUseQueueActions {
  /** Keeps a new entry before its first send, so a reload or a business switch cannot lose it. */
  enqueue: (entry: NewStockUse) => void;
  /** Marks a send as begun. */
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  /** Takes out an entry the server refused while the cashier still has the form open. */
  remove: (id: string) => void;
  /** Takes out a refused entry for good, and keeps who did it for the History. */
  discard: (id: string, operatorToken: string | null) => void;
  /** Forgets a discard once the History has it, or never will. */
  settleDiscard: (id: string) => void;
  markFailed: (id: string, error: string, unanswered?: boolean) => void;
  /** Keeps an entry that could not be sent in line for another try. */
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  /** Puts entries whose send was cut off by a crash back in line: the server knows a repeat. */
  requeueStalled: () => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => QueuedStockUse[];
  latestDiscards: () => DiscardedStockUse[];
}

const STORED_AS = 'pos-stock-use-queue';
const tabs: SharedLists = shareAcrossTabs(posBusinessStorage, STORED_AS, ['queue', 'discards'], () => useStockUseQueueStore);

export const useStockUseQueueStore = create<StockUseQueueState & StockUseQueueActions>()(
  persist(
    tabs.onLatest((set, get) => {
      const change = (id: string, to: (entry: QueuedStockUse) => Partial<QueuedStockUse>): void =>
        set((s) => ({ queue: s.queue.map((q) => (q.id === id ? { ...q, ...to(q) } : q)) }));
      const remove = (id: string): void => set((s) => ({ queue: s.queue.filter((q) => q.id !== id) }));
      return {
        queue: [],
        discards: [],
        enqueue: (entry) =>
          set((s) => ({
            queue: [
              ...s.queue,
              {
                ...entry,
                id: entry.request.clientKey,
                queuedAt: new Date().toISOString(),
                retries: 1,
                status: 'syncing' as const,
              },
            ],
          })),
        retry: (id) => change(id, (q) => ({ retries: q.retries + 1, status: 'syncing' })),
        markSynced: remove,
        remove,
        discard: (id, operatorToken) => {
          const entry = get().latest().find((q) => q.id === id);
          if (!entry) return;
          const { businessId, request, cashierName, lastError } = entry;
          const discarded: DiscardedStockUse = {
            id,
            businessId,
            queuedAt: new Date().toISOString(),
            operatorToken,
            entry: { request, operatorToken: entry.operatorToken, cashierName, lastError },
          };
          // Stored before the entry goes: a crash between the two keeps both, never neither.
          set((s) => ({ discards: s.discards.some((d) => d.id === id) ? s.discards : [...s.discards, discarded] }));
          remove(id);
        },
        settleDiscard: (id) => set((s) => ({ discards: s.discards.filter((d) => d.id !== id) })),
        markFailed: (id, lastError, unanswered = false) =>
          change(id, () => ({ status: 'failed', lastError, unanswered })),
        markWaiting: (id, lastError, tries) => change(id, () => ({ status: 'pending', lastError, ...tries })),
        requeueStalled: () =>
          set((s) => ({
            queue: s.queue.map((q) => (q.status === 'syncing' ? { ...q, status: 'pending' as const } : q)),
          })),
        latest: () => {
          tabs.readLatest();
          return get().queue;
        },
        latestDiscards: () => {
          tabs.readLatest();
          return get().discards;
        },
      };
    }),
    {
      name: STORED_AS,
      storage: tabs.storage,
      skipHydration: true,
      partialize: ({ queue, discards }) => ({ queue, discards }),
    }
  )
);
