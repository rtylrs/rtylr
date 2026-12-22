import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { resolveTenantBusinessId } from '@voxire/api';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { posBusinessStorage } from '../services/storage/posTenantStorage';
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
  /** Name of `userId` when that is the signed-in cashier. */
  cashierName?: string;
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

/** Who counted, and when. */
export interface CountedBy {
  userId?: string | null;
  cashierName?: string;
  countedAt?: string;
}

export interface CloseCountNotice extends CountedBy {
  id: string;
  differences: CountDifference[];
}

interface CloseReplayNotice extends CountedBy {
  id: string;
  replayed: true;
}

interface SessionCloseQueueState {
  queue: QueuedSessionClose[];
  countNotices: CloseCountNotice[];
  // Older tabs render differences on every count notice.
  replayNotices: CloseReplayNotice[];
}

function hasNotice(state: SessionCloseQueueState, id: string): boolean {
  return (
    state.countNotices.some((notice) => notice.id === id) ||
    state.replayNotices.some((notice) => notice.id === id)
  );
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
  addCountNotice: (differences: CountDifference[], by?: CountedBy, id?: string) => void;
  addReplayNotice: (by: CountedBy, id?: string) => void;
  dismissCountNotice: (id: string) => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => QueuedSessionClose[];
  clear: () => void;
}

const STORED_AS = 'pos-session-close-queue';
const tabs: SharedLists = shareAcrossTabs(
  posBusinessStorage,
  STORED_AS,
  ['queue', 'countNotices', 'replayNotices'],
  () => useSessionCloseQueueStore
);

export const useSessionCloseQueueStore = create<
  SessionCloseQueueState & SessionCloseQueueActions
>()(
  persist(
    tabs.onLatest((set, get) => ({
      queue: [],
      countNotices: [],
      replayNotices: [],
      enqueue: (payload, businessIdOrMeta) => {
        const meta: QueuedSessionCloseMeta =
          typeof businessIdOrMeta === 'object' && businessIdOrMeta !== null
            ? businessIdOrMeta
            : { businessId: businessIdOrMeta };
        const { employee } = useEmployeeSessionStore.getState();
        const userId =
          meta.userId ??
          nonEmptyStringOrNull(employee?.id) ??
          nonEmptyStringOrNull(useUserStore.getState().userId);
        const queued: QueuedSessionClose = {
          id: 'sc_' + Math.random().toString(36).slice(2, 10),
          businessId: meta.businessId ?? resolveTenantBusinessId(),
          locationId: meta.locationId ?? useTerminalContextStore.getState().locationId,
          sessionId: meta.sessionId ?? positiveIntOrNull(payload.sessionId),
          userId,
          ...(employee && employee.id === userId ? { cashierName: employee.name } : {}),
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
      addCountNotice: (differences, by, id = crypto.randomUUID()) =>
        set((state) => {
          if (hasNotice(state, id)) return state;
          return { countNotices: [...state.countNotices, { id, differences, ...by }] };
        }),
      addReplayNotice: ({ userId, cashierName, countedAt }, id = crypto.randomUUID()) =>
        set((state) => {
          if (hasNotice(state, id)) return state;
          const notice: CloseReplayNotice = { id, replayed: true, userId, cashierName, countedAt };
          return { replayNotices: [...state.replayNotices, notice] };
        }),
      dismissCountNotice: (id) =>
        set((state) => ({
          countNotices: state.countNotices.filter((notice) => notice.id !== id),
          replayNotices: state.replayNotices.filter((notice) => notice.id !== id),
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
    }
  )
);
