import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { resolveTenantBusinessId } from '@voxire/api';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { posBusinessStorage } from '../services/storage/posTenantStorage';
import { useTerminalContextStore } from './terminalContextStore';
import { useRegisterSessionStore } from './registerSessionStore';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { useUserStore } from './userStore';
import type { FailedTries, OfflineQueuedOrder, OfflineTender } from '../types/pos';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';

function resolveCurrentBusinessId(): string | null {
  return resolveTenantBusinessId();
}

function positiveIntOrNull(value: unknown): number | null {
  const num = typeof value === 'string' ? Number(value.trim()) : Number(value);
  if (!Number.isInteger(num) || num <= 0) return null;
  return num;
}

function nonEmptyStringOrNull(value: unknown): string | null {
  if (typeof value === 'number' && Number.isFinite(value) && value > 0) {
    return String(Math.floor(value));
  }
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed ? trimmed : null;
}

/**
 * What checkout already knows about the sale when it hands it to the queue.
 * Both halves must land in the SAME write as the entry: a queue entry with no
 * tender is a sale that took cash and can never be charged, and one with no key
 * is a charge the server refuses.
 */
export interface OfflineQueueEntryMeta {
  tender: OfflineTender;
  idempotencyKey: string;
  businessId?: string | null;
  locationId?: number | null;
  sessionId?: number | null;
  userId?: string | null;
}

interface OfflineQueueState {
  queue: OfflineQueuedOrder[];
  online: boolean;
}

interface OfflineQueueActions {
  /**
   * `meta` is optional so callers that predate the tender, and entries restored
   * from an older build, still enqueue: the store fills in a placeholder
   * tender the drain then repairs from the payload, and a per-entry key. One
   * entry is one user action, so a per-entry key is the right granularity for
   * everything the drain replays.
   */
  enqueue: (order: CreateOrderRequest, meta?: Partial<OfflineQueueEntryMeta>) => OfflineQueuedOrder;
  setOnline: (online: boolean) => void;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  /** `unanswered` when the server may have the sale all the same. */
  markFailed: (id: string, err: string, unanswered?: boolean) => void;
  /** Keep an entry that could not be sent in line for another try. */
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  /**
   * Recover entries stranded in 'syncing' by a crash. One without an order id
   * may exist on the server, so it fails as unanswered instead of going again.
   */
  requeueStalled: () => void;
  /** Persist the order id from createOrder before the charge is attempted. */
  recordServerOrderId: (id: string, serverOrderId: string) => void;
  /**
   * Complete a pre-upgrade entry in place. The replay calls this before its
   * first send so the key it mints is persisted, and the retry after a failure
   * reuses it instead of minting a fresh one for the same sale.
   */
  ensureReplayable: (id: string, meta: OfflineQueueEntryMeta) => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => OfflineQueuedOrder[];
  clear: () => void;
}

const STORED_AS = 'pos-offline-queue';
const tabs: SharedLists = shareAcrossTabs(posBusinessStorage, STORED_AS, ['queue'], () => useOfflineQueueStore);

export const useOfflineQueueStore = create<OfflineQueueState & OfflineQueueActions>()(
  persist(
    tabs.onLatest((set, get) => ({
      queue: [],
      online: typeof navigator !== 'undefined' ? navigator.onLine : true,
      enqueue: (order, meta) => {
        const locationId =
          meta?.locationId ??
          positiveIntOrNull(order.locationId) ??
          useTerminalContextStore.getState().locationId;
        const sessionId =
          meta?.sessionId ??
          positiveIntOrNull(order.sessionId) ??
          useRegisterSessionStore.getState().activeSession?.id ??
          null;
        const userId =
          meta?.userId ??
          nonEmptyStringOrNull(useEmployeeSessionStore.getState().employee?.id) ??
          nonEmptyStringOrNull(useUserStore.getState().userId);

        const queued: OfflineQueuedOrder = {
          id: 'oq_' + Math.random().toString(36).slice(2, 10),
          businessId: meta?.businessId ?? resolveCurrentBusinessId(),
          locationId,
          sessionId,
          userId,
          order,
          queuedAt: new Date().toISOString(),
          retries: 0,
          status: 'pending',
          tender: meta?.tender ?? {
            paymentMethod: order.paymentMethod ?? 'cash',
            amountPaid: 0,
            localOrderId: '',
          },
          idempotencyKey: meta?.idempotencyKey ?? crypto.randomUUID(),
        };
        set((s) => ({ queue: [...s.queue, queued] }));
        return queued;
      },
      setOnline: (online) => set({ online }),
      retry: (id) =>
        set((s) => ({
          queue: s.queue.map((q) =>
            q.id === id ? { ...q, retries: q.retries + 1, status: 'syncing' as const } : q
          ),
        })),
      markSynced: (id) => set((s) => ({ queue: s.queue.filter((q) => q.id !== id) })),
      markFailed: (id, err, unanswered = false) =>
        set((s) => ({
          queue: s.queue.map((q) =>
            q.id === id
              ? { ...q, status: 'failed' as const, lastError: err, unanswered, failedAt: new Date().toISOString() }
              : q
          ),
        })),
      markWaiting: (id, error, tries) =>
        set((s) => ({
          queue: s.queue.map((q) =>
            q.id === id
              ? { ...q, status: 'pending' as const, lastError: error, ...tries }
              : q
          ),
        })),
      requeueStalled: () =>
        set((s) => ({
          queue: s.queue.map((q) => {
            if (q.status !== 'syncing') return q;
            return q.serverOrderId
              ? { ...q, status: 'pending' as const }
              : { ...q, status: 'failed' as const, unanswered: true };
          }),
        })),
      recordServerOrderId: (id, serverOrderId) =>
        set((s) => ({
          queue: s.queue.map((q) => (q.id === id ? { ...q, serverOrderId } : q)),
        })),
      ensureReplayable: (id, meta) =>
        set((s) => ({
          queue: s.queue.map((q) =>
            q.id === id ? { ...q, tender: meta.tender, idempotencyKey: meta.idempotencyKey } : q
          ),
        })),
      latest: () => {
        tabs.readLatest();
        return get().queue;
      },
      clear: () => set({ queue: [] }),
    })),
    {
      name: STORED_AS,
      storage: tabs.storage,
      skipHydration: true,
      partialize: (state) => ({ queue: state.queue }),
    }
  )
);

// Initialize online listeners once at module load (safe in Tauri webview).
// On reconnect we flip the `online` flag AND fire a window event so any
// consumer wired to drain the queue gets woken up. Before this the
// queue would sit indefinitely after a reconnect (audit P0 #4).
//
// The actual API replay lives outside this store so it stays
// dependency-free; the listener here is just the trigger surface. Wire
// the replay against the `rtylr-offline-queue-reconnected` event.
if (typeof window !== 'undefined') {
  window.addEventListener('online', () => {
    useOfflineQueueStore.getState().setOnline(true);
    const activeBusinessId = resolveCurrentBusinessId();
    const pending = useOfflineQueueStore
      .getState()
      .queue.filter(
        (q) => q.status === 'pending' && activeBusinessId !== null && q.businessId === activeBusinessId
      );
    if (pending.length > 0) {
      window.dispatchEvent(
        new CustomEvent<{ count: number }>('rtylr-offline-queue-reconnected', {
          detail: { count: pending.length },
        })
      );
    }
  });
  window.addEventListener('offline', () => useOfflineQueueStore.getState().setOnline(false));
}
