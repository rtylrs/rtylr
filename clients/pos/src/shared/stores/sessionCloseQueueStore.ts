import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { peekPinnedBusinessId, readTokenBusinessId } from '@voxire/api';
import { getCookie } from '../services/api/cookies';
import type { SessionClosePayload } from '../../features/close-session/closeSessionWorkflow';

function resolveCurrentBusinessId(): string | null {
  return readTokenBusinessId(getCookie('token')) ?? peekPinnedBusinessId();
}

export interface QueuedSessionClose {
  id: string;
  businessId?: string | null;
  payload: SessionClosePayload;
  queuedAt: string;
  retries: number;
  lastError?: string;
  status: 'pending' | 'syncing' | 'failed';
}

interface SessionCloseQueueState {
  queue: QueuedSessionClose[];
}

interface SessionCloseQueueActions {
  enqueue: (payload: SessionClosePayload, businessId?: string | null) => QueuedSessionClose;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string) => void;
  /** Reset entries stranded in 'syncing' by a crash back to 'pending'. */
  requeueStalled: () => void;
  clear: () => void;
}

export const useSessionCloseQueueStore = create<
  SessionCloseQueueState & SessionCloseQueueActions
>()(
  persist(
    (set) => ({
      queue: [],
      enqueue: (payload, businessId) => {
        const queued: QueuedSessionClose = {
          id: 'sc_' + Math.random().toString(36).slice(2, 10),
          businessId: businessId ?? resolveCurrentBusinessId(),
          payload,
          queuedAt: new Date().toISOString(),
          retries: 0,
          status: 'pending',
        };
        set((state) => ({ queue: [queued, ...state.queue] }));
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
      requeueStalled: () =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.status === 'syncing' ? { ...item, status: 'pending' as const } : item
          ),
        })),
      clear: () => set({ queue: [] }),
    }),
    { name: 'pos-session-close-queue' }
  )
);
