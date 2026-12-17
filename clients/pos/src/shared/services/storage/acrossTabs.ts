import type { PersistStorage, StorageValue } from 'zustand/middleware';
import { getTenantKey } from '@voxire/api';
import { reportNotStored } from '../../stores/queueWarningStore';
import { isPersistenceSuppressed, withPersistenceSuppressed, type posBusinessStorage } from './posTenantStorage';
import { parseRow, storedRows, type Lists, type Row, type Stored, type Texts } from './storedRows';

interface ListStore<K extends string> {
  getState(): Lists<K>;
  setState(lists: object): void;
}

type CreateStore<T> = (set: (change: Partial<T> | ((state: T) => Partial<T>)) => void, get: () => T) => T;

export interface SharedLists {
  storage: PersistStorage<unknown>;
  /** Takes over what is stored now. */
  readLatest: () => void;
  /** Wraps a store's own functions, so that each change starts from what is stored. */
  onLatest: <T>(create: CreateStore<T>) => CreateStore<T>;
}

const tries = (row: Row): number => row.retries ?? 0;

const oldestFirst = (rows: Row[]): Row[] =>
  [...rows].sort((a, b) => (a.queuedAt ?? '').localeCompare(b.queuedAt ?? ''));

/** An order id is never given up: without it the next send makes a second order. */
function keepOrderId(text: string, other: Row): string {
  const row = parseRow(text);
  if (row.serverOrderId || !other.serverOrderId) return text;
  return JSON.stringify({ ...row, serverOrderId: other.serverOrderId });
}

/**
 * The later of two versions of a row. `last` is what this tab last saw stored:
 * when that has not changed, the difference is this tab's own.
 */
function laterOf(own: string, stored: string, last: string | undefined): string {
  if (own === stored) return own;
  const mine = parseRow(own);
  const theirs = parseRow(stored);
  return stored === last || tries(mine) > tries(theirs) ? keepOrderId(own, theirs) : keepOrderId(stored, mine);
}

/**
 * A waiting row that somebody may have sent already becomes one that was being
 * sent. The next pass then asks the cashier about a sale, and sends an entry or
 * a close again only where the server knows it again.
 */
function inDoubt(text: string): string {
  const row = parseRow(text);
  return row.status === 'pending' ? JSON.stringify({ ...row, status: 'syncing', retries: tries(row) + 1 }) : text;
}

/**
 * Applies the list of a tab on an older version to `texts`. Such a tab stores
 * only what it knows itself, with every change. So a row that is missing there
 * may be sent, cleared, or just unknown to it, and nothing tells which. It is
 * never removed for that: it stays, in doubt unless only this tab knew it.
 */
function takeOlder(texts: Texts, older: Texts, finished: Set<string>, ownSales: Set<string>): void {
  for (const [row, text] of older) {
    if (finished.has(row)) continue;
    ownSales.delete(row);
    const own = texts.get(row);
    if (own === undefined) {
      texts.set(row, text);
      continue;
    }
    const mine = parseRow(own);
    const theirs = parseRow(text);
    const isSameTry = tries(theirs) === tries(mine);
    const isOutcome = isSameTry && mine.status === 'syncing' && theirs.status !== 'syncing';
    // Both tried it once more, and only that tab is still at it.
    const isBeingSent = isSameTry && mine.status === 'pending' && theirs.status === 'syncing';
    const isLater = tries(theirs) > tries(mine) || isOutcome || isBeingSent;
    texts.set(row, isLater ? keepOrderId(text, mine) : keepOrderId(own, theirs));
  }
  for (const [row, own] of texts) {
    if (!older.has(row) && !ownSales.has(row)) texts.set(row, inDoubt(own));
  }
}

/**
 * Every open tab of the till keeps its own copy of a stored list. If each wrote
 * its copy back, one tab would drop what another has just added and bring back
 * what it removed. So a tab first takes over what is stored, then makes its
 * change, and stores rows one by one (see `storedRows`).
 *
 * A row is gone when it was removed on purpose: it is among the finished ones,
 * or its key was there and is not any more. A row that is only missing stays.
 *
 * A tab that hears of a change answers with nothing but rows that are not
 * stored yet. Anything more, and two tabs in a full storage would answer each
 * other for ever.
 */
export function shareAcrossTabs<K extends string>(
  whole: typeof posBusinessStorage,
  name: string,
  keys: readonly K[],
  store: () => ListStore<K>
): SharedLists {
  const rows = storedRows(whole, name, keys);
  /** The business this tab last exchanged rows for, and what was stored then. */
  let seenIn: string | null = null;
  let seen: Texts = new Map();
  let seenKeys = new Set<string>();
  /** The rows this tab had then. It removes no other ones. */
  let held = new Set<string>();
  /** What this tab has removed and could not store as finished yet. */
  const finished = new Set<string>();
  /** Sales this tab took, which no older version has seen. */
  let ownSales = new Set<string>();
  /** Rows of the business before this one. */
  let elsewhere = new Set<string>();

  const toTexts = (lists: Lists<K>): Texts =>
    new Map(keys.flatMap((list) => lists[list].map((row) => [`${list}:${row.id}`, JSON.stringify(row)] as const)));

  const see = (stored: Stored): void => {
    seen = new Map([...stored.onlyInList, ...stored.rows]);
    seenKeys = stored.keys;
  };

  const report = (texts: Texts): void =>
    reportNotStored(
      name,
      [...texts].filter(([row, text]) => seen.get(row) !== text).map(([row]) => row.slice(row.indexOf(':') + 1))
    );

  const storeFinished = (stored: Stored): void => {
    if (finished.size > 0 && rows.writeFinished([...stored.finished, ...finished])) finished.clear();
  };

  const show = (texts: Texts): void => {
    const state = store().getState();
    const shown = new Map(keys.flatMap((list) => state[list].map((row) => [`${list}:${row.id}`, row] as const)));
    const lists = rows.toLists(texts);
    for (const list of keys) {
      lists[list] = oldestFirst(lists[list]).map((row) => {
        const old = shown.get(`${list}:${row.id}`);
        return old && JSON.stringify(old) === texts.get(`${list}:${row.id}`) ? old : row;
      });
    }
    const isChanged = keys.some(
      (list) => lists[list].length !== state[list].length || lists[list].some((row, i) => row !== state[list][i])
    );
    if (isChanged) withPersistenceSuppressed(() => store().setState(lists));
  };

  /** Brings this tab and the storage together. */
  const exchange = (base: string): void => {
    const stored = rows.read();
    const isEmpty = !stored.hasList && stored.keys.size === 0;
    if (isEmpty && seenIn !== null && seenIn !== base) return;
    if (seenIn !== base) forget(base);
    const own: Texts = new Map([...toTexts(store().getState())].filter(([row]) => !elsewhere.has(row)));
    const gone = new Set([...stored.finished, ...finished]);

    const texts: Texts = new Map();
    for (const [row, text] of stored.rows) {
      if (gone.has(row)) continue;
      const mine = own.get(row);
      texts.set(row, mine === undefined ? text : laterOf(mine, text, seen.get(row)));
    }
    for (const [row, text] of own) {
      const lostItsKey = stored.hasList && seenKeys.has(row) && !stored.keys.has(row);
      if (!texts.has(row) && !gone.has(row) && !lostItsKey) texts.set(row, text);
    }
    see(stored);

    const canStore = stored.hasList && !isPersistenceSuppressed();
    if (stored.older) {
      takeOlder(texts, stored.older, gone, ownSales);
      if (canStore) rows.write(stored, texts);
    } else if (canStore) rows.add(stored, texts);
    if (canStore) {
      for (const row of stored.keys) if (gone.has(row)) rows.removeRow(row);
      storeFinished(stored);
      see(rows.read());
    }

    held = new Set(texts.keys());
    show(texts);
    report(texts);
  };

  /** Starts with another business. What this tab still shows of the one before is not stored under this one. */
  const forget = (base: string): void => {
    elsewhere = seenIn === null ? new Set() : held;
    seenIn = base;
    seen = new Map();
    seenKeys = new Set();
    held = new Set();
    finished.clear();
    ownSales = new Set();
  };

  /** Stores a change this tab has made. */
  const write = (lists: Lists<K>): void => {
    if (isPersistenceSuppressed()) return;
    const texts = toTexts(lists);
    const base = getTenantKey(name);
    if (base && seenIn !== base) {
      forget(base);
    }
    for (const row of elsewhere) texts.delete(row);
    const gone = [...held].filter((row) => !texts.has(row));
    for (const row of gone) finished.add(row);
    for (const row of texts.keys()) {
      if (!held.has(row)) ownSales.add(row);
    }
    held = new Set(texts.keys());
    if (base) {
      const stored = rows.read();
      for (const row of gone) rows.removeRow(row);
      const all: Texts = new Map([...stored.rows, ...stored.onlyInList].filter(([row]) => !finished.has(row)));
      for (const [row, text] of texts) {
        // Not this tab's change: another one has just changed or removed the row.
        if (seen.get(row) !== text) all.set(row, text);
      }
      rows.write(stored, all);
      storeFinished(stored);
      see(rows.read());
    }
    report(texts);
  };

  const readLatest = (): void => {
    const base = getTenantKey(name);
    if (base) exchange(base);
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('storage', (event) => {
      // A sign-out in another tab empties the browser's storage. This tab keeps
      // what it has, and stores it again with its next change.
      if (event.newValue === null && (event.key === null || event.key === seenIn)) {
        seen = new Map();
        seenKeys = new Set();
      }
      if (event.key?.startsWith(`${name}:`)) readLatest();
    });
  }

  return {
    storage: {
      getItem: () => {
        const base = getTenantKey(name);
        if (!base) return null;
        exchange(base);
        return { state: rows.toLists(toTexts(store().getState())), version: 0 };
      },
      setItem: (_name, { state }: StorageValue<unknown>) => write(state as Lists<K>),
      removeItem: () => write(rows.toLists(new Map())),
    },
    readLatest,
    onLatest: (create) => (set, get) =>
      create((change) => {
        readLatest();
        set(change);
      }, get),
  };
}
