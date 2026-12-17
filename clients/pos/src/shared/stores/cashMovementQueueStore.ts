import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { resolveTenantBusinessId } from '@voxire/api';
import { posBusinessStorage } from '../services/storage/posTenantStorage';
import { useTerminalContextStore } from './terminalContextStore';
import { useRegisterSessionStore } from './registerSessionStore';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { useUserStore } from './userStore';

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

export type QueuedCashMovementAction = 'drop' | 'paid_out' | 'paid_in' | 'expense' | 'swap';

/**
 * A currency swap inside the drawer: out_amount of out_currency leaves it and
 * in_amount of in_currency comes in, each with the till's rate at the time.
 */
export interface CurrencySwapPayload {
  /** Generated once per swap, so a retry of the same swap is never recorded twice. */
  swap_key: string;
  out_currency: string;
  out_amount: number;
  out_exchange_rate?: string | null;
  in_currency: string;
  in_amount: number;
  in_exchange_rate?: string | null;
}

export interface CashMovementPayload {
  branch_id: number;
  terminal_id?: number | null;
  session_id: number;
  employee_id: number;
  amount: number;
  reason?: string | null;
  /** What the cashier added to the reason. */
  note?: string | null;
  /** Generated once per entry, so a retry of the same entry is never recorded twice. */
  client_entry_id?: string | null;
  /** When the cashier made the entry, kept for entries sent later from the queue. */
  occurred_at?: string | null;
  /** The entry's currency; absent means the location's own. */
  currency?: string | null;
  /**
   * The rate the till used: how much of the currency one unit of the base
   * buys. Kept with a queued entry, so one synced later still carries the
   * rate the till had when the cash moved.
   */
  exchange_rate?: string | null;
  /**
   * The PIN employee token in force when the entry was made. Kept with the
   * entry so one synced later still names the employee who made it, even if
   * someone else has signed in since.
   */
  operator_token?: string | null;
  /** Set on, and only on, a queued currency swap. */
  swap?: CurrencySwapPayload | null;
  /** Where cash in came from: the safe for a top-up; absent means outside the business. */
  source?: 'safe' | null;
  /** The paper receipt's number, when there is no photo or as well as one. */
  reference_number?: string | null;
  /** Who issued the receipt: the shop or person named on it. */
  receipt_name?: string | null;
  /** What was bought or paid for. */
  description?: string | null;
  /** The Finance expense category, on an expense only. */
  category_id?: string | null;
}

export interface QueuedCashMovement {
  id: string;
  businessId?: string | null;
  locationId?: number | null;
  sessionId?: number | null;
  userId?: string | null;
  action: QueuedCashMovementAction;
  payload: CashMovementPayload;
  queuedAt: string;
  retries: number;
  lastError?: string;
  status: 'pending' | 'syncing' | 'failed';
}

interface CashMovementQueueState {
  queue: QueuedCashMovement[];
}

interface CashMovementQueueActions {
  enqueue: (
    movement: Pick<QueuedCashMovement, 'action' | 'payload'> & {
      businessId?: string | null;
      locationId?: number | null;
      sessionId?: number | null;
      userId?: string | null;
    }
  ) => QueuedCashMovement;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string) => void;
  /** Reset entries stranded in 'syncing' by a crash back to 'pending'. */
  requeueStalled: () => void;
  clear: () => void;
}

export const useCashMovementQueueStore = create<
  CashMovementQueueState & CashMovementQueueActions
>()(
  persist(
    (set) => ({
      queue: [],
      enqueue: ({ action, payload, businessId, locationId, sessionId, userId }) => {
        const resolvedLocationId =
          locationId ??
          positiveIntOrNull(payload.branch_id) ??
          useTerminalContextStore.getState().locationId;
        const resolvedSessionId =
          sessionId ??
          positiveIntOrNull(payload.session_id) ??
          useRegisterSessionStore.getState().activeSession?.id ??
          null;
        const resolvedUserId =
          userId ??
          nonEmptyStringOrNull(payload.employee_id) ??
          nonEmptyStringOrNull(useEmployeeSessionStore.getState().employee?.id) ??
          nonEmptyStringOrNull(useUserStore.getState().userId);

        const queued: QueuedCashMovement = {
          id: 'cm_' + Math.random().toString(36).slice(2, 10),
          businessId: businessId ?? resolveTenantBusinessId(),
          locationId: resolvedLocationId,
          sessionId: resolvedSessionId,
          userId: resolvedUserId,
          action,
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
    {
      name: 'pos-cash-movement-queue',
      storage: posBusinessStorage,
      skipHydration: true,
    }
  )
);
