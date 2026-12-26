import type { LinkLegacyCashMovementRequest } from '@voxire/voxie/pos/cash/v1/types';
import { storedRows } from '../services/storage/storedRows';
import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createTenantStateStorage, getTenantKey, readTenantItem, resolveTenantBusinessId, writeTenantItem } from '@voxire/api';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { posBusinessStorage, withPersistenceSuppressed } from '../services/storage/posTenantStorage';
import { useTerminalContextStore } from './terminalContextStore';
import { useRegisterSessionStore } from './registerSessionStore';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { useUserStore } from './userStore';
import type { FailedTries } from '../types/pos';
import type { UndoTarget } from './cashDrawerStore';
import { finalUndoRefusal } from './undoneEntries';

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

export type QueuedCashMovementAction = 'drop' | 'paid_out' | 'paid_in' | 'expense' | 'swap' | 'void';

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
  /** Set on a queued currency swap, and on the undo of one. */
  swap?: CurrencySwapPayload | null;
  /** What an undo undoes. The undo's own key is client_entry_id. */
  undoes?: UndoTarget | null;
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
  /** The supplier an expense paid, as the till last knew it; absent for a name typed at the till. */
  supplier_id?: string | null;
  /** Sent with supplier_id, so the server can fall back to the name if the id is no longer valid. */
  supplier_name?: string | null;
  /** The supplier's open purchase order that the goods confirm, on a supplier payment only. */
  purchase_order_id?: string | null;
  /** What arrived with a supplier payment; each line adds stock at the till's location. */
  items?: CashMovementItem[] | null;
}

/** One product that arrived, as the cashier entered it. */
export interface CashMovementItem {
  product_id: string;
  /** How much arrived, as a decimal string with at most three decimals. */
  quantity: string;
  /** What one unit cost in the entry's currency; absent to use the order's or the product's cost. */
  unit_cost?: string | null;
  /** The purchase order line this confirms. */
  purchase_order_item_id?: string | null;
}

export interface LegacyCashLink {
  request: Omit<LinkLegacyCashMovementRequest, 'operatorToken'>;
  deviceId: string;
  managerId: string;
  rosterId: string;
  cashierId: string;
  queuedAt: string;
}

export interface QueuedCashMovement {
  legacyLink?: LegacyCashLink;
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
  /** The code of the server's refusal; absent when it gave none or never answered. */
  refusal?: string;
  /**
   * The cashier put this refused undo away. The row stays while its register
   * is open: an entry whose undo has no row left reads as undone.
   */
  dismissed?: true;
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
export function canSendTwice({ action, payload }: Pick<QueuedCashMovement, 'action' | 'payload'>): boolean {
  const key = action === 'swap' ? payload.swap?.swap_key : payload.client_entry_id;
  if (typeof key !== 'string' || key.trim() !== key || key.length < 8 || key.length > 64) return false;
  return new TextEncoder().encode(key).length <= 64;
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
  markFailed: (id: string, error: string, refusal?: string | null) => void;
  /** Puts an undo the server refused for good away: its entry counts as if it was never undone. */
  dismissUndo: (id: string) => void;
  /** Keep an entry that could not be sent in line for another try. */
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  /** A lost first response can leave even a zero-retry cash entry in doubt. */
  requeueStalled: (businessId?: string | null, onlyId?: string) => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => QueuedCashMovement[];
  setLink: (entry: QueuedCashMovement, link?: LegacyCashLink) => boolean;
  finishLink: (entry: QueuedCashMovement) => boolean;
}

const STORED_AS = 'pos-cash-movement-queue';
const rows = storedRows(posBusinessStorage, STORED_AS, ['queue']);
const recovery = storedRows(posBusinessStorage, STORED_AS, ['recovery']);
const recoveryScope = (id: string, expectedBusinessId: string) => ({
  expectedBusinessId,
  getScopeParts: () => ['recovery', id],
  onUnavailable: (): never => { throw new Error('Unavailable cash recovery storage'); },
});

// Only an explicit link or acknowledgement can change a recovery row. Older tabs
// can finish the ordinary queue row while the request is still in flight.
const originalBySnapshot = new WeakMap<QueuedCashMovement, QueuedCashMovement | undefined>();

// A recovery proof can mask a different movement reusing the same local ID.
// Hold both drawers until the conflicting rows can be reconciled.
export function cashSessionIds(entry: QueuedCashMovement): Set<number> {
  const ordinary = originalBySnapshot.get(entry);
  const ids = new Set([Number(entry.payload.session_id)]);
  if (entry.sessionId) ids.add(Number(entry.sessionId));
  if (ordinary && ordinary.businessId === entry.businessId) {
    ids.add(Number(ordinary.payload.session_id));
    if (ordinary.sessionId) ids.add(Number(ordinary.sessionId));
  }
  return ids;
}

function ordinaryCash({ queue }: CashMovementQueueState): CashMovementQueueState {
  return {
    queue: queue.flatMap((item) => (originalBySnapshot.has(item) ? (originalBySnapshot.get(item) ?? []) : item)),
  };
}

function withRecoveredCash(queue: QueuedCashMovement[], shown: QueuedCashMovement[]) {
  const businessId = resolveTenantBusinessId();
  if (!businessId) return queue;
  const snapshots = recovery.read().rows;
  if (!snapshots.size) return queue;
  const result = new Map(queue.map((item) => [item.id, item]));
  const visible = new Map(shown.map((item) => [item.id, item]));
  for (const [key, text] of snapshots) {
    const snapshot: QueuedCashMovement = JSON.parse(text);
    if (
      key !== 'recovery:' + snapshot.id ||
      snapshot.businessId !== businessId ||
      snapshot.status !== 'failed' ||
      !snapshot.payload ||
      canSendTwice(snapshot)
    )
      continue;
    const previous = visible.get(snapshot.id);
    // A manager's selection is tied to this exact object while its proof stays unchanged.
    const item =
      previous && originalBySnapshot.has(previous) && JSON.stringify(previous) === text ? previous : snapshot;
    originalBySnapshot.set(item, result.get(item.id));
    result.set(item.id, item);
  }
  return [...result.values()].sort((a, b) => (a.queuedAt ?? '').localeCompare(b.queuedAt ?? ''));
}

function showCash({ queue }: Partial<CashMovementQueueState> = {}) {
  const state = useCashMovementQueueStore.getState();
  const next = withRecoveredCash(queue ?? ordinaryCash(state).queue, state.queue);
  if (next.length !== state.queue.length || next.some((item, index) => item !== state.queue[index]))
    withPersistenceSuppressed(() => useCashMovementQueueStore.setState({ queue: next }));
}

function sameMovement(entry: QueuedCashMovement, stored: QueuedCashMovement): boolean {
  if (!stored.payload) return false;
  const details = (payload: CashMovementPayload) =>
    Object.entries(payload)
      .filter(([key]) => key !== 'operator_token')
      .sort(([a], [b]) => a.localeCompare(b));
  return (
    stored.id === entry.id &&
    stored.businessId === entry.businessId &&
    stored.locationId === entry.locationId &&
    stored.sessionId === entry.sessionId &&
    stored.userId === entry.userId &&
    stored.action === entry.action &&
    stored.queuedAt === entry.queuedAt &&
    JSON.stringify(details(stored.payload)) === JSON.stringify(details(entry.payload))
  );
}

export function storedCashMatches(entry: QueuedCashMovement): boolean {
  if (!entry.businessId || entry.businessId !== resolveTenantBusinessId()) return false;
  if (entry.legacyLink && !originalBySnapshot.has(entry)) return false;
  const protectedText = readTenantItem(STORED_AS, recoveryScope(entry.id, entry.businessId));
  const key = 'queue:' + entry.id;
  const stored = rows.read(true);
  const ordinary = stored.rows.get(key);
  if (protectedText === null && !originalBySnapshot.has(entry)) return ordinary === JSON.stringify(entry);
  if (protectedText !== JSON.stringify(entry)) return false;
  // Discard may have removed the original. A different movement reusing its ID must survive.
  if (stored.finished.includes(key)) return true;
  const text = ordinary ?? stored.onlyInList.get(key);
  return text === undefined ? !stored.keys.has(key) : sameMovement(entry, JSON.parse(text));
}

const tabs: SharedLists = shareAcrossTabs(posBusinessStorage, STORED_AS, ['queue'], () => ({
  getState: () => ordinaryCash(useCashMovementQueueStore.getState()),
  setState: showCash,
}));

if (typeof window !== 'undefined') {
  window.addEventListener('storage', (event) => {
    const base = getTenantKey(STORED_AS);
    if (base && event.key?.startsWith(base + ':recovery:')) showCash();
  });
}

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
        set((state) => ({
          queue: [...state.queue.filter((row) => !row.dismissed || row.sessionId === resolvedSessionId), queued],
        }));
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
            item.id === id && canSendTwice(item) && !originalBySnapshot.has(item)
              ? { ...item, staged: undefined, refusal: undefined, retries: item.retries + 1, status: 'syncing' as const }
              : item
          ),
        })),
      markSynced: (id) =>
        set((state) => ({
          queue: state.queue.filter((item) => item.id !== id || !canSendTwice(item)),
        })),
      markFailed: (id, error, refusal) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id && !originalBySnapshot.has(item)
              ? { ...item, status: 'failed' as const, lastError: error, refusal: refusal ?? undefined }
              : item
          ),
        })),
      dismissUndo: (id) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id && finalUndoRefusal(item) ? { ...item, dismissed: true as const } : item
          ),
        })),
      markWaiting: (id, error, tries) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.id === id && !originalBySnapshot.has(item)
              ? { ...item, status: 'pending' as const, lastError: error, ...tries }
              : item
          ),
        })),
      requeueStalled: (businessId = resolveTenantBusinessId(), onlyId) =>
        set((state) => ({
          queue: state.queue.map((item) => {
            if (onlyId && item.id !== onlyId) return item;
            if (!businessId || item.businessId?.trim() !== businessId || item.status === 'failed') return item;
            if (!canSendTwice(item) || (item.staged && item.status === 'syncing')) return { ...item, status: 'failed' as const };
            return item.status === 'syncing' ? { ...item, status: 'pending' as const } : item;
          }),
        })),
      latest: () => {
        tabs.readLatest();
        showCash();
        return get().queue;
      },
      setLink: (entry, link) => {
        if (!entry.businessId || !get().latest().includes(entry) || !storedCashMatches(entry)) return false;
        if (entry.legacyLink && link && JSON.stringify(entry.legacyLink) !== JSON.stringify(link)) return false;
        const { operator_token, ...payload } = entry.payload;
        const text = JSON.stringify({ ...entry, payload, legacyLink: link });
        const key = recoveryScope(entry.id, entry.businessId);
        if (readTenantItem(STORED_AS, key) !== text) writeTenantItem(STORED_AS, text, key);
        if (readTenantItem(STORED_AS, key) !== text) return false;
        showCash();
        return true;
      },
      finishLink: (entry) => {
        const key = 'queue:' + entry.id;
        if (
          !entry.legacyLink ||
          !originalBySnapshot.has(entry) ||
          !get().latest().includes(entry) ||
          !storedCashMatches(entry)
        )
          return false;
        // Store the completion first so a storage failure cannot resurrect a lost row after restart.
        if (!rows.writeFinished([...rows.read(true).finished, key])) return false;
        // Rebuild the compatibility list from unfinished rows, including those without a key.
        const remaining = rows.read(true);
        if (!remaining.older) rows.write(remaining, remaining.rows);
        tabs.readLatest();
        const cleaned = rows.read(true);
        if (
          !cleaned.finished.includes(key) ||
          cleaned.keys.has(key) ||
          cleaned.onlyInList.has(key) ||
          !storedCashMatches(entry)
        )
          return false;
        recovery.removeRow('recovery:' + entry.id);
        showCash();
        return !get().queue.some((item) => item.id === entry.id);
      },
    })),
    {
      name: STORED_AS,
      storage: tabs.storage,
      partialize: (state) => ordinaryCash(state),
      // The shared storage exchanges ordinary rows with this store during getItem.
      merge: (_, state) => ({
        ...state,
        queue: withRecoveredCash(ordinaryCash(state).queue, state.queue),
      }),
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

// An interrupted first post or an old entry with no retry key may already be on the server.
export function stagedCashBlocksClose(businessId: string, sessionId: number): boolean {
  if (businessId !== resolveTenantBusinessId()) return true;
  try {
    const { rows: stored, onlyInList, finished } = rows.read(true);
    const protectedKeys = recovery.read().keys;
    const matches = (entry: QueuedCashMovement) =>
      entry.businessId?.trim() === businessId &&
      (entry.staged || protectedKeys.has('recovery:' + entry.id) || !canSendTwice(entry)) &&
      cashSessionIds(entry).has(sessionId);
    for (const [key, text] of new Map([...onlyInList, ...stored])) {
      if (!finished.includes(key) && matches(JSON.parse(text))) return true;
    }
    // Recovery uses separate keys beside a queue-only compatibility list.
    // An older tab can remove the ordinary row while its proof is still pending.
    for (const key of protectedKeys) {
      const id = key.slice('recovery:'.length);
      const text = readTenantItem(STORED_AS, recoveryScope(id, businessId));
      if (!text) return true;
      const snapshot: QueuedCashMovement = JSON.parse(text);
      if (snapshot.id !== id || snapshot.businessId !== businessId || snapshot.status !== 'failed' ||
          !snapshot.payload || canSendTwice(snapshot) || matches(snapshot)) return true;
    }
    return useCashMovementQueueStore.getState().queue.some(matches);
  } catch {
    console.warn('Could not check unresolved cash reservations before closing');
    return true;
  }
}
