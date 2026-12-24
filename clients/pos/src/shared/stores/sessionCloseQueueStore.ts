import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { readTenantItem, resolveTenantBusinessId, writeTenantItem } from '@voxire/api';
import { shareAcrossTabs, type SharedLists } from '../services/storage/acrossTabs';
import { posBusinessStorage, withPersistenceSuppressed } from '../services/storage/posTenantStorage';
import { useTerminalContextStore } from './terminalContextStore';
import { useEmployeeSessionStore } from './employeeSessionStore';
import { activeCloseScope, canRetryClose, sameCloseOperator, type CloseScope } from '../../features/close-session/closeIdentity';
import { storedRows } from '../services/storage/storedRows';
import type { FailedTries } from '../types/pos';
import type { SessionClosePayload } from '../../features/close-session/closeSessionWorkflow';

function positiveIntOrNull(value: unknown): number | null {
  const num = Number(value);
  if (!Number.isInteger(num) || num <= 0) return null;
  return num;
}

export interface QueuedSessionCloseMeta {
  reservation?: CloseScope;
  businessId?: string | null;
  locationId?: number | null;
  sessionId?: number | null;
  userId?: string | null;
}

export interface QueuedSessionClose {
  /** Missing on older closes that must remain available for recovery. */
  scope?: CloseScope;
  legacy?: true;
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

export interface CloseReceipt {
  id: string;
  scope: CloseScope;
  countedAt: string;
  retries?: number;
  kind: 'replay' | 'difference' | 'confirmed';
}

interface SessionCloseQueueState {
  queue: QueuedSessionClose[];
  receipts: CloseReceipt[];
}

export function sameQueuedClose(a: QueuedSessionClose, b: QueuedSessionClose): boolean {
  return a.id === b.id && a.queuedAt === b.queuedAt &&
    a.businessId === b.businessId && a.sessionId === b.sessionId &&
    a.userId === b.userId && a.locationId === b.locationId &&
    JSON.stringify(a.scope) === JSON.stringify(b.scope) &&
    JSON.stringify(a.payload) === JSON.stringify(b.payload);
}

export function canSendClose(entry: QueuedSessionClose): entry is QueuedSessionClose & { scope: CloseScope } {
  const { scope } = entry;
  return !entry.legacy && !!scope && Number.isSafeInteger(scope.sessionId) && scope.sessionId > 0 &&
    scope.sessionId === entry.sessionId && entry.sessionId === entry.payload.sessionId &&
    scope.businessId === entry.businessId && scope.userId === entry.userId &&
    scope.locationId === entry.locationId && sameCloseOperator(scope);
}

interface SessionCloseQueueActions {
  enqueue: (
    payload: SessionClosePayload,
    businessIdOrMeta?: string | null | QueuedSessionCloseMeta
  ) => QueuedSessionClose;
  reserve: (payload: SessionClosePayload, scope: CloseScope) => QueuedSessionClose | null;
  retry: (id: string) => void;
  markSynced: (id: string) => void;
  markFailed: (id: string, error: string) => void;
  /** Keep an entry that could not be sent in line for another try. */
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  /** Reset entries stranded in 'syncing' by a crash back to 'pending'. */
  requeueStalled: (id?: string) => void;
  recordReceipt: (receipt: CloseReceipt, entry?: QueuedSessionClose) => boolean;
  dismissCountNotice: (id: string) => void;
  /** The queue as it is stored now, also when another tab has just changed it. */
  latest: () => QueuedSessionClose[];
  clear: () => void;
}

// Older clients can send or discard any close in the original queue.
const STORED_AS = 'pos-scoped-session-closes';
const LEGACY_KEY = 'pos-session-close-queue';
const scoped = storedRows(posBusinessStorage, STORED_AS, ['closes']);
const legacy = storedRows(posBusinessStorage, LEGACY_KEY, ['queue']);

/** Read-only proof before a new posting. Never repair or overwrite recovery rows here. */
export function outstandingClosesForTrade() {
  const outstanding = [...useSessionCloseQueueStore.getState().queue];
  for (const source of [scoped, legacy]) {
    const { rows, onlyInList, finished } = source.read(true);
    for (const [key, text] of new Map([...onlyInList, ...rows])) {
      if (finished.includes(key)) continue;
      const item: QueuedSessionClose | CloseReceipt = JSON.parse(text);
      if (item?.id && 'payload' in item && item.payload) {
        outstanding.push(item);
      } else if (!item?.id || !('kind' in item) || !item.scope ||
          !['confirmed', 'difference', 'replay'].includes(item.kind)) {
        throw new Error('Invalid drawer close record');
      }
    }
  }
  return outstanding;
}

function legacyCloses(): QueuedSessionClose[] {
  const businessId = resolveTenantBusinessId();
  if (!businessId) return [];
  const unresolved: QueuedSessionClose[] = [];
  try {
    const { rows, onlyInList, finished } = legacy.read();
    for (const [key, text] of new Map([...onlyInList, ...rows])) {
      if (finished.includes(key)) continue;
      const item: QueuedSessionClose = JSON.parse(text);
      if (!item?.id || !item.payload || (item.businessId && item.businessId !== businessId)) {
        console.warn('Leaving an unrecognized close in its original queue');
        continue;
      }
      unresolved.push({ ...item, scope: undefined, legacy: true, status: 'failed' });
    }
  } catch (error) {
    console.warn('Could not read the legacy session close queue', error);
    // A malformed list item can prevent the row reader reaching its valid siblings.
    const raw = readTenantItem(LEGACY_KEY);
    if (raw) {
      try {
        const data: { state?: { queue?: QueuedSessionClose[] } } = JSON.parse(raw);
        for (const item of data.state?.queue ?? []) {
          if (item?.id && item.payload && (!item.businessId || item.businessId === businessId)) {
            unresolved.push({ ...item, scope: undefined, legacy: true, status: 'failed' });
          }
        }
      } catch {
        console.warn('Leaving unreadable session closes in the original queue for recovery');
      }
    }
  }
  return unresolved;
}

// A receipt replaces its queued payload under the very same storage key.
// Legacy records remain read-only in the original queue.
function persisted({ queue, receipts }: SessionCloseQueueState) {
  return { closes: [...receipts, ...queue.filter((entry) => !entry.legacy)] };
}

function unpack(lists: unknown): SessionCloseQueueState {
  const state: SessionCloseQueueState = { queue: [], receipts: [] };
  if (lists && typeof lists === 'object' && 'closes' in lists && Array.isArray(lists.closes)) {
    for (const row of lists.closes) {
      if (row?.id && row.payload) state.queue.push(row);
      else if (row?.id && row.scope && ['replay', 'difference', 'confirmed'].includes(row.kind)) {
        state.receipts.push(row);
      }
    }
  }
  const known = new Set(persisted(state).closes.map(({ id }) => id));
  state.queue.push(...legacyCloses().filter((item) => !known.has(item.id)));
  return state;
}

const tabs: SharedLists = shareAcrossTabs(posBusinessStorage, STORED_AS, ['closes'], () => ({
  getState: () => persisted(useSessionCloseQueueStore.getState()),
  setState: (lists) => useSessionCloseQueueStore.setState(unpack(lists)),
}));

export const useSessionCloseQueueStore = create<
  SessionCloseQueueState & SessionCloseQueueActions
>()(
  persist<SessionCloseQueueState & SessionCloseQueueActions, [], [], unknown>(
    tabs.onLatest((set, get) => ({
      queue: [],
      receipts: [],
      enqueue: (payload, businessIdOrMeta) => {
        const meta: QueuedSessionCloseMeta =
          typeof businessIdOrMeta === 'object' && businessIdOrMeta !== null
            ? businessIdOrMeta
            : { businessId: businessIdOrMeta };
        const { employee } = useEmployeeSessionStore.getState();
        const userId = meta.userId ?? employee?.id ?? null;
        const scope = meta.reservation ?? activeCloseScope();
        const queued: QueuedSessionClose = {
          id: 'sc_' + crypto.randomUUID(),
          scope: scope && scope.sessionId === payload.sessionId ? scope : undefined,
          businessId: meta.businessId ?? resolveTenantBusinessId(),
          locationId: meta.locationId ?? useTerminalContextStore.getState().locationId,
          sessionId: meta.sessionId ?? positiveIntOrNull(payload.sessionId),
          userId,
          ...(employee && employee.id === userId ? { cashierName: employee.name } : {}),
          payload: structuredClone(payload),
          queuedAt: new Date().toISOString(),
          retries: meta.reservation ? 1 : 0,
          status: meta.reservation ? 'syncing' : 'pending',
        };
        set((state) => ({ queue: [...state.queue, queued] }));
        return queued;
      },
      reserve: (payload, scope) => {
        const open = get().latest();
        if (!canRetryClose(scope) || open.some((item) =>
          (item.sessionId ?? item.payload.sessionId) === scope.sessionId
        )) return null;
        const entry = get().enqueue({ ...payload, sessionId: scope.sessionId }, { reservation: scope });
        const key = { getScopeParts: () => ['closes', entry.id] };
        if (readTenantItem(STORED_AS, key) === JSON.stringify(entry)) return structuredClone(entry);
        // No request has been submitted. A failed reservation is not a retry.
        get().markSynced(entry.id);
        return null;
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
      requeueStalled: (id) =>
        set((state) => ({
          queue: state.queue.map((item) =>
            item.status === 'syncing' && (!id || id === item.id) ? { ...item, status: 'pending' as const } : item
          ),
        })),
      recordReceipt: (receipt, entry) => {
        const { id, scope } = receipt;
        if (!sameCloseOperator(scope)) return false;
        tabs.readLatest();
        const outstanding = get().queue.find((item) => item.id === id);
        if (entry && (!outstanding || !sameQueuedClose(outstanding, entry) || !canSendClose(entry) ||
            receipt.countedAt !== entry.queuedAt || JSON.stringify(scope) !== JSON.stringify(entry.scope))) return false;
        if (!entry && outstanding) return false;
        if (get().receipts.some((notice) => notice.id === id)) return true;

        // Write and verify the replacement before changing the in-memory queue.
        // A full store must leave the original payload available for an exact retry.
        const key = { getScopeParts: () => ['closes', id] };
        const text = JSON.stringify({ ...receipt, retries: outstanding?.retries });
        writeTenantItem(STORED_AS, text, key);
        if (readTenantItem(STORED_AS, key) !== text) return false;
        tabs.readLatest();
        set((state) => ({
          receipts: state.receipts.filter((notice) => notice.kind !== 'confirmed'),
        }));
        return true;
      },
      dismissCountNotice: (id) =>
        set((state) => ({
          receipts: state.receipts.filter((notice) =>
            notice.id !== id || !sameCloseOperator(notice.scope) || state.queue.some((entry) => entry.id === id)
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
      partialize: persisted,
      merge: (lists, state) => ({ ...state, ...unpack(lists) }),
      skipHydration: true,
    }
  )
);

if (typeof window !== 'undefined') {
  window.addEventListener('storage', (event) => {
    if (!event.key?.startsWith(LEGACY_KEY + ':')) return;
    const store = useSessionCloseQueueStore;
    withPersistenceSuppressed(() => store.setState(unpack(persisted(store.getState()))));
  });
}
