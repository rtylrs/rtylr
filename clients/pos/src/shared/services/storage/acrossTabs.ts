import type { PersistStorage, StorageValue } from 'zustand/middleware';
import { getTenantKey, readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import { isPersistenceSuppressed, withPersistenceSuppressed, type posBusinessStorage } from './posTenantStorage';

interface Row {
  id: string;
  queuedAt?: string;
}

type Lists<K extends string> = Record<K, Row[]>;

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

/**
 * Every open tab of the till keeps its own copy of a stored list. If each wrote
 * the whole list back, one tab would drop what another has just added and bring
 * back what it removed. So each row also has a key of its own, which only the
 * tab that changes that row writes, and a row without its key is gone.
 *
 * The list is still written to `whole`, for a version of the till from before the
 * row keys. Such a version writes it without the `rows` mark, and then the list
 * is right and the keys are made again from it.
 */
export function shareAcrossTabs<K extends string>(
  whole: typeof posBusinessStorage,
  name: string,
  keys: readonly K[],
  store: () => ListStore<K>
): SharedLists {
  /** The text of each row key this tab has last read or written. */
  let seen = new Map<string, string>();
  let seenIn: string | null = null;

  const rowKey = (base: string, list: K, id: string): string => `${base}:${list}:${id}`;

  /** Where the tenant storage finds the row of this key: the list and the id. */
  const rowScope = (base: string, key: string): { getScopeParts: () => string[] } => ({
    getScopeParts: () => key.slice(base.length + 1).split(':'),
  });

  const readRows = (base: string): Map<string, string> => {
    const rows = new Map<string, string>();
    const stored = Array.from({ length: window.localStorage.length }, (_, i) => window.localStorage.key(i));
    for (const list of keys) {
      const prefix = rowKey(base, list, '');
      for (const key of stored) {
        const text = key?.startsWith(prefix) ? readTenantItem(name, rowScope(base, key)) : null;
        if (key && text !== null) rows.set(key, text);
      }
    }
    return rows;
  };

  const writeAll = (base: string, lists: Lists<K>, before: Map<string, string>): void => {
    const rows = new Map(
      keys.flatMap((list) => lists[list].map((row) => [rowKey(base, list, row.id), JSON.stringify(row)] as const))
    );
    for (const [key, text] of rows) if (before.get(key) !== text) writeTenantItem(name, text, rowScope(base, key));
    for (const key of before.keys()) if (!rows.has(key)) removeTenantItem(name, rowScope(base, key));
    const state = Object.fromEntries(keys.map((list) => [list, lists[list]]));
    const marked = { state, version: 0, rows: true };
    whole?.setItem(name, marked);
  };

  /** What is stored now, or null when there is nothing or it cannot be read. */
  const read = (): Lists<K> | null => {
    const base = getTenantKey(name);
    if (!base) return null;
    try {
      const stored = parseList(readTenantItem(name), keys);
      let rows = readRows(base);
      if (stored && !stored.hasRows) {
        writeAll(base, stored.lists, rows);
        rows = readRows(base);
      }
      seen = rows;
      seenIn = base;
      if (!stored && rows.size === 0) return null;
      return Object.fromEntries(
        keys.map((list) => {
          const place = new Map(stored?.lists[list].map((row, index) => [row.id, index]));
          const prefix = `${base}:${list}:`;
          const ofList = [...rows].flatMap(([key, text]) => (key.startsWith(prefix) ? [JSON.parse(text) as Row] : []));
          // A row the list has lost to another tab's write goes last, by its own time.
          const placeOf = (row: Row): number => place.get(row.id) ?? place.size;
          return [
            list,
            ofList.sort((x, y) => placeOf(x) - placeOf(y) || (x.queuedAt ?? '').localeCompare(y.queuedAt ?? '')),
          ];
        })
      ) as Lists<K>;
    } catch {
      return null;
    }
  };

  const write = (lists: Lists<K>): void => {
    const base = getTenantKey(name);
    if (!base || isPersistenceSuppressed()) return;
    writeAll(base, lists, seenIn === base ? seen : readRows(base));
    // A full storage refuses without a word: what is not there now is kept in this tab.
    read();
  };

  const readLatest = (): void => {
    const base = getTenantKey(name);
    if (!base) return;
    const before = seenIn === base ? seen : new Map<string, string>();
    const switched = seenIn !== null && seenIn !== base;
    const stored = read();
    // A sign-out in another tab empties the browser's storage, key by key. This
    // tab keeps what it has and stores it again with its next change.
    if (!stored || readTenantItem(name) === null) return;
    if (!switched && sameRows(before, seen)) return;
    const state = store().getState();
    // The browser can refuse a write, for one when the sign-in has just run
    // out. A row that was never stored is therefore kept, not taken as removed.
    const unsaved = (list: K): Row[] =>
      switched
        ? []
        : state[list].filter(({ id }) => {
            const key = rowKey(base, list, id);
            return !before.has(key) && !seen.has(key);
          });
    const merged = Object.fromEntries(keys.map((list) => [list, [...stored[list], ...unsaved(list)]]));
    if (keys.some((list) => unsaved(list).length > 0)) store().setState(merged);
    else withPersistenceSuppressed(() => store().setState(merged));
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('storage', (event) => {
      if (event.newValue === null && (event.key === null || event.key === seenIn)) seen = new Map();
      if (event.key?.startsWith(`${name}:`)) readLatest();
    });
  }

  return {
    storage: {
      getItem: () => {
        const state = read();
        return state && { state, version: 0 };
      },
      setItem: (_name, { state }: StorageValue<unknown>) => write(state as Lists<K>),
      removeItem: () => write(Object.fromEntries(keys.map((list) => [list, []])) as unknown as Lists<K>),
    },
    readLatest,
    onLatest: (create) => (set, get) =>
      create((change) => {
        readLatest();
        set(change);
      }, get),
  };
}

function sameRows(a: Map<string, string>, b: Map<string, string>): boolean {
  return a.size === b.size && [...a].every(([key, text]) => b.get(key) === text);
}

function parseList<K extends string>(
  text: string | null,
  keys: readonly K[]
): { lists: Lists<K>; hasRows: boolean } | null {
  const value = JSON.parse(text ?? 'null') as { state?: Partial<Record<K, unknown>>; rows?: unknown } | null;
  if (!value?.state) return null;
  const { state } = value;
  const lists = Object.fromEntries(
    keys.map((key) => [key, Array.isArray(state[key]) ? state[key] : []])
  ) as Lists<K>;
  return { lists, hasRows: value.rows === true };
}
