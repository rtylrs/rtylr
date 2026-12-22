import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createTenantStateStorage, resolveTenantBusinessId } from '@voxire/api';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { storedRows } from '../services/storage/storedRows';
import { posBusinessStorage } from '../services/storage/posTenantStorage';
import { useTerminalContextStore } from './terminalContextStore';
import { useRegisterSessionStore } from './registerSessionStore';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { useUserStore } from './userStore';
import type { FailedTries } from '../types/pos';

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
  /** The name behind userId when the entry was made; absent on an older entry. */
  cashierName?: string;
  action: QueuedCashMovementAction;
  payload: CashMovementPayload;
  queuedAt: string;
  retries: number;
  lastError?: string;
  /** Failed sends counted towards giving up; absent on an entry from an older version. */
  failedAttempts?: number;
  failingSince?: string;
  status: 'pending' | 'syncing' | 'failed';
  /** Original operator, retained through the first timeout until a retry actually starts. */
  staged?: { accountId: string | null; posUserId: string | null };
}

/**
 * Whether the server recognises a second send of the same entry. An entry from
 * before client entry ids is recorded again each time it arrives.
 */
export function canSendTwice({ payload }: Pick<QueuedCashMovement, 'payload'>): boolean {
  return Boolean(payload.client_entry_id || payload.swap?.swap_key);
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
      reserve?: boolean;
    }
  ) => QueuedCashMovement;
  finishReservation: (claim: QueuedCashMovement, next: 'pending' | 'failed' | 'retired') => boolean;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string) => void;
  /** Keep an entry that could not be sent in line for another try. */
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  /**
   * Reset entries stranded in 'syncing' by a crash back to 'pending', or to
   * 'failed' when sending one twice would record it twice.
   */
  requeueStalled: () => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => QueuedCashMovement[];
  clear: () => void;
}

const STORED_AS = 'pos-cash-movement-queue';
const tabs: SharedLists = shareAcrossTabs(posBusinessStorage, STORED_AS, ['queue'], () => useCashMovementQueueStore);

export const useCashMovementQueueStore = create<
  CashMovementQueueState & CashMovementQueueActions
>()(
  persist(
    tabs.onLatest((set, get) => ({
      queue: [],
      enqueue: ({ action, payload, businessId, locationId, sessionId, userId, reserve }) => {
        const resolvedLocationId =
          locationId ??
          positiveIntOrNull(payload.branch_id) ??
          useTerminalContextStore.getState().locationId;
        const resolvedSessionId =
          sessionId ??
          positiveIntOrNull(payload.session_id) ??
          useRegisterSessionStore.getState().activeSession?.id ??
          null;
        const employee = useEmployeeSessionStore.getState().employee;
        const resolvedUserId =
          userId ??
          nonEmptyStringOrNull(payload.employee_id) ??
          nonEmptyStringOrNull(employee?.id) ??
          nonEmptyStringOrNull(useUserStore.getState().userId);

        const queued: QueuedCashMovement = {
          id: 'cm_' + crypto.randomUUID(),
          businessId: businessId ?? resolveTenantBusinessId(),
          locationId: resolvedLocationId,
          sessionId: resolvedSessionId,
          userId: resolvedUserId,
          ...(employee && employee.id === resolvedUserId ? { cashierName: employee.name } : {}),
          action,
          payload: structuredClone(payload),
          queuedAt: new Date().toISOString(),
          ...(reserve ? { staged: {
            accountId: useUserStore.getState().userId,
            posUserId: employee?.posUserId ?? null,
          } } : {}),
          retries: reserve ? 1 : 0,
          status: reserve ? 'syncing' : 'pending',
        };
        set((state) => ({ queue: [...state.queue, queued] }));
        return queued;
      },
      finishReservation: (claim, next) => {
        let matched = false;
        if (claim.businessId !== resolveTenantBusinessId() || !claim.staged) return false;
        set(state => {
          const current = state.queue.find(row => row.id === claim.id);
          if (!current || JSON.stringify(current) !== JSON.stringify(claim)) return state;
          matched = true;
          return { queue: next === 'retired'
            ? state.queue.filter(row => row !== current)
            : state.queue.map(row => row === current ? { ...row, status: next } : row) };
        });
        return matched;
      },
      retry: (id) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id
              ? { ...item, staged: undefined, retries: item.retries + 1, status: 'syncing' as const }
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
            item.status !== 'syncing' || (item.staged && item.businessId !== resolveTenantBusinessId())
              ? item
              : { ...item, status: !item.staged && canSendTwice(item) ? ('pending' as const) : ('failed' as const) }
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
    }
  )
);

export function cashReservationStorage(claim: QueuedCashMovement) {
  const businessId = claim.businessId;
  if (!businessId || businessId !== resolveTenantBusinessId() || !claim.staged) return null;
  const storage = (list: 'queue' | 'outcome') => createTenantStateStorage({
    expectedBusinessId: businessId,
    getScopeParts: () => [list, claim.id],
    onUnavailable: (): never => { throw new Error('Unavailable cash reservation storage'); },
  });
  const row = storage('queue');
  const outcome = storage('outcome');
  return {
    readRow: () => row.getItem(STORED_AS),
    readOutcome: () => outcome.getItem(STORED_AS),
    writeOutcome: (text: string) => outcome.setItem(STORED_AS, text),
    removeOutcome: () => outcome.removeItem(STORED_AS),
  };
}

export function storedCashReservation(claim: QueuedCashMovement): boolean {
  return cashReservationStorage(claim)?.readRow() === JSON.stringify(claim);
}

const cashRows = storedRows(posBusinessStorage, STORED_AS, ['queue']);

// A staged entry may already be on the server. Closing past it prevents reconciliation.
export function stagedCashBlocksClose(businessId: string, sessionId: number): boolean {
  if (businessId !== resolveTenantBusinessId()) return true;
  const matches = (entry: QueuedCashMovement) => !!entry.staged && entry.businessId === businessId &&
    (Number(entry.sessionId) === sessionId || Number(entry.payload.session_id) === sessionId);
  try {
    const { rows, onlyInList, finished } = cashRows.read(true);
    for (const [key, text] of new Map([...onlyInList, ...rows])) {
      if (!finished.includes(key) && matches(JSON.parse(text))) return true;
    }
    return useCashMovementQueueStore.getState().queue.some(matches);
  } catch {
    console.warn('Could not check unresolved cash reservations before closing');
    return true;
  }
}
