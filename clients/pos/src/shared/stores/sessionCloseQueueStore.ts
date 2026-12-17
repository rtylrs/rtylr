import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { resolveTenantBusinessId } from '@voxire/api';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { useTerminalContextStore } from './terminalContextStore';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { useUserStore } from './userStore';
import type { FailedTries } from '../types/pos';
import type { SessionClosePayload } from '../../features/close-session/closeSessionWorkflow';

function positiveIntOrNull(value: unknown): number | null {
  const num = Number(value);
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

export interface QueuedSessionCloseMeta {
  businessId?: string | null;
  locationId?: number | null;
  sessionId?: number | null;
  userId?: string | null;
}

export interface QueuedSessionClose {
  id: string;
  businessId?: string | null;
  locationId?: number | null;
  sessionId?: number | null;
  userId?: string | null;
  payload: SessionClosePayload;
  queuedAt: string;
  retries: number;
  lastError?: string;
  /** Failed sends counted towards giving up; absent on an entry from an older version. */
  failedAttempts?: number;
  failingSince?: string;
  status: 'pending' | 'syncing' | 'failed';
}

/** One currency counted at a close: what this till sent and what the server has. Null is not counted. */
export interface CountDifference {
  currency: string;
  sent: number | null;
  recorded: number | null;
}

/** A close the server had already recorded with another count. Kept until the cashier dismisses it. */
export interface CloseCountNotice {
  id: string;
  differences: CountDifference[];
}

interface SessionCloseQueueState {
  queue: QueuedSessionClose[];
  countNotices: CloseCountNotice[];
}

interface SessionCloseQueueActions {
  enqueue: (
    payload: SessionClosePayload,
    businessIdOrMeta?: string | null | QueuedSessionCloseMeta
  ) => QueuedSessionClose;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string) => void;
  /** Keep an entry that could not be sent in line for another try. */
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  /** Reset entries stranded in 'syncing' by a crash back to 'pending'. */
  requeueStalled: () => void;
  addCountNotice: (differences: CountDifference[]) => void;
  dismissCountNotice: (id: string) => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => QueuedSessionClose[];
  clear: () => void;
}

const STORED_AS = 'pos-session-close-queue';
const tabs: SharedLists = shareAcrossTabs(STORED_AS, ['queue', 'countNotices'], () => useSessionCloseQueueStore);

export const useSessionCloseQueueStore = create<
  SessionCloseQueueState & SessionCloseQueueActions
>()(
  persist(
    tabs.onLatest((set, get) => ({
      queue: [],
      countNotices: [],
      enqueue: (payload, businessIdOrMeta) => {
        const meta: QueuedSessionCloseMeta =
          typeof businessIdOrMeta === 'object' && businessIdOrMeta !== null
            ? businessIdOrMeta
            : { businessId: businessIdOrMeta };
        const queued: QueuedSessionClose = {
          id: 'sc_' + Math.random().toString(36).slice(2, 10),
          businessId: meta.businessId ?? resolveTenantBusinessId(),
          locationId: meta.locationId ?? useTerminalContextStore.getState().locationId,
          sessionId: meta.sessionId ?? positiveIntOrNull(payload.sessionId),
          userId:
            meta.userId ??
            nonEmptyStringOrNull(useEmployeeSessionStore.getState().employee?.id) ??
            nonEmptyStringOrNull(useUserStore.getState().userId),
          payload,
          queuedAt: new Date().toISOString(),
          retries: 0,
          status: 'pending',
        };
        set((state) => ({ queue: [...state.queue, queued] }));
        return queued;
      },
      retry: (id) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id
              ? { ...item, retries: item.retries + 1, status: 'syncing' as const }
              : item
          ),
        })),
      markSynced: (id) =>
        set((state) => ({ queue: state.queue.filter((item) => item.id !== id) })),
      markFailed: (id, error) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id ? { ...item, status: 'failed' as const, lastError: error } : item
          ),
        })),
      markWaiting: (id, error, tries) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id
              ? { ...item, status: 'pending' as const, lastError: error, ...tries }
              : item
          ),
        })),
      requeueStalled: () =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.status === 'syncing' ? { ...item, status: 'pending' as const } : item
          ),
        })),
      addCountNotice: (differences) =>
        set((state) => ({ countNotices: [...state.countNotices, { id: crypto.randomUUID(), differences }] })),
      dismissCountNotice: (id) =>
        set((state) => ({ countNotices: state.countNotices.filter((notice) => notice.id !== id) })),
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
    }
  )
);
