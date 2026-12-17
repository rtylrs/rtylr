import type { PersistStorage, StorageValue } from 'zustand/middleware';
import { getTenantKey, readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import { reportNotStored } from '../../stores/queueWarningStore';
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

/** Rows as they are stored, by "list:id". */
type Texts = Map<string, string>;

/** What this version remembers about tabs that are still on a version without row keys. */
interface OlderNotes {
  /** The rows of the last list such a tab stored, each with a hash of its text. */
  taken: Record<string, string>;
  /** Rows this version has removed, the latest last. */
  finished: string[];
}

/** How many removed rows are remembered. A tab from before the update can bring back an older one. */
const FINISHED_KEPT = 300;
const OLDER = { getScopeParts: () => ['older'] };

const scopeOf = (row: string): { getScopeParts: () => string[] } => {
  const split = row.indexOf(':');
  return { getScopeParts: () => [row.slice(0, split), row.slice(split + 1)] };
};

/**
 * Every open tab of the till keeps its own copy of a stored list. If each wrote
 * the whole list back, one tab would drop what another has just added and bring
 * back what it removed. So each row also has a key of its own, which only the
 * tab that changes that row writes, and a row without its key is gone.
 *
 * The list is still written to `whole`, for a version of the till from before
 * the row keys. It is also where a row stays whose own key did not fit into a
 * full storage: `loose` says which, by their place in the list.
 *
 * An older version writes the list without the `rows` mark, and only with what
 * that tab knows. See `takeOlder` for what is taken from it.
 */
export function shareAcrossTabs<K extends string>(
  whole: typeof posBusinessStorage,
  name: string,
  keys: readonly K[],
  store: () => ListStore<K>
): SharedLists {
  /** What was stored when this tab last looked, and which of it only the list holds. */
  let seen: Texts = new Map();
  let loose = new Set<string>();
  let seenIn: string | null = null;
  let taken: OlderNotes['taken'] = {};
  /** Notes a full storage refused. */
  let unwrittenNotes: OlderNotes | null = null;
  /** Whether a change of this tab may take the place of row keys that are only copies. */
  let makesRoom = true;

  const toTexts = (lists: Lists<K>): Texts =>
    new Map(keys.flatMap((list) => lists[list].map((row) => [`${list}:${row.id}`, JSON.stringify(row)] as const)));

  const toLists = (texts: Texts): Lists<K> => {
    const lists = Object.fromEntries(keys.map((list) => [list, [] as Row[]])) as Lists<K>;
    for (const [row, text] of texts) lists[row.slice(0, row.indexOf(':')) as K].push(JSON.parse(text) as Row);
    return lists;
  };

  const readRows = (base: string): Texts => {
    const rows: Texts = new Map();
    const stored = Array.from({ length: window.localStorage.length }, (_, i) => window.localStorage.key(i));
    for (const key of stored) {
      const row = key?.startsWith(`${base}:`) ? key.slice(base.length + 1) : '';
      if (!keys.some((list) => row.startsWith(`${list}:`))) continue;
      const text = readTenantItem(name, scopeOf(row));
      if (text !== null) rows.set(row, text);
    }
    return rows;
  };

  const readNotes = (): OlderNotes => {
    const stored = JSON.parse(readTenantItem(name, OLDER) ?? 'null') as OlderNotes | null;
    const finished = new Set([...(stored?.finished ?? []), ...(unwrittenNotes?.finished ?? [])]);
    return { taken: unwrittenNotes?.taken ?? stored?.taken ?? {}, finished: [...finished] };
  };

  const writeNotes = (notes: OlderNotes): void => {
    const text = JSON.stringify({ ...notes, finished: notes.finished.slice(-FINISHED_KEPT) });
    unwrittenNotes = put(name, text, OLDER) ? null : notes;
  };

  /** Notes what is stored, without taking anything over. */
  const look = (base: string): { texts: Texts; keyed: Texts; list: StoredList | null } => {
    const list = parseList(readTenantItem(name), keys);
    const keyed = readRows(base);
    const texts: Texts = new Map();
    if (seenIn !== base) {
      taken = {};
      unwrittenNotes = null;
    }
    loose = new Set();
    for (const [row, text] of list?.texts ?? []) {
      const own = keyed.get(row);
      if (list?.loose.has(row) || (!list?.marked && own === undefined)) {
        texts.set(row, text);
        loose.add(row);
      } else if (own !== undefined) texts.set(row, own);
    }
    // A row the list has lost to another tab's write goes last, by its own time.
    const rest = [...keyed].filter(([row]) => !texts.has(row)).map(([row, text]) => ({ row, text, at: addedAt(text) }));
    for (const { row, text } of rest.sort((a, b) => a.at.localeCompare(b.at))) texts.set(row, text);
    seen = texts;
    seenIn = base;
    return { texts, keyed, list };
  };

  const putList = (texts: Texts, notKeyed: Set<string>): boolean => {
    const rows = [...texts.keys()];
    const places = rows.flatMap((row, place) => (notKeyed.has(row) ? [place] : []));
    const marked = {
      state: toLists(texts),
      version: 0,
      rows: true,
      ...(places.length > 0 ? { loose: places.length === rows.length ? true : places } : {}),
    };
    whole?.setItem(name, marked);
    return readTenantItem(name) === JSON.stringify(marked);
  };

  /** Stores the rows this tab has changed, each under its own key, and the list. */
  const writeRows = (base: string, texts: Texts, gone: string[], isChanged: (row: string) => boolean): void => {
    const keyed = readRows(base);
    for (const row of gone) {
      if (keyed.delete(row)) removeTenantItem(name, scopeOf(row));
    }
    const notKeyed = new Set<string>();
    for (const [row, text] of texts) {
      // Not this tab's change: another one has just changed or removed the row.
      if (keyed.get(row) === text || !isChanged(row)) continue;
      if (put(name, text, scopeOf(row))) keyed.set(row, text);
      else notKeyed.add(row);
    }
    let stored = putList(texts, notKeyed);
    const copies = [...texts].filter(([row, text]) => keyed.get(row) === text);
    const dropped: [string, string][] = [];
    while (!stored && makesRoom && copies.length > 0) {
      for (const [row, text] of copies.splice(0, Math.max(1, dropped.length))) {
        removeTenantItem(name, scopeOf(row));
        notKeyed.add(row);
        dropped.push([row, text]);
      }
      stored = putList(texts, notKeyed);
    }
    if (!stored) dropped.forEach(([row, text]) => put(name, text, scopeOf(row)));
    look(base);
  };

  /**
   * Takes over a list from a tab on an older version. That tab knows only what
   * was stored when it was opened, and what it did itself. So a row it leaves
   * out is gone only when an earlier list of an older version had it, a row
   * this version has removed stays removed, and a copy that did not change
   * since that earlier list changes nothing.
   */
  const takeOlder = (base: string, older: Texts, keyed: Texts): Texts => {
    const notes = readNotes();
    const finished = new Set(notes.finished);
    const mine: Texts = new Map(keyed);
    for (const row of loose) if (!mine.has(row)) mine.set(row, seen.get(row) ?? '');
    const texts: Texts = new Map();
    for (const [row, text] of older) {
      if (finished.has(row)) continue;
      const own = mine.get(row);
      if (!own) texts.set(row, text);
      else if (notes.taken[row] === hash(text)) texts.set(row, own);
      else texts.set(row, JSON.stringify({ ...(JSON.parse(own) as Row), ...(JSON.parse(text) as Row) }));
    }
    const isGone = (row: string): boolean => finished.has(row) || row in notes.taken || row in taken;
    for (const [row, own] of mine) if (own && !older.has(row) && !isGone(row)) texts.set(row, own);

    taken = Object.fromEntries([...older].map(([row, text]) => [row, hash(text)]));
    if (isPersistenceSuppressed()) return texts;
    writeNotes({ taken, finished: notes.finished });
    const gone = [...keyed.keys()].filter((row) => !texts.has(row));
    writeRows(base, texts, gone, () => true);
    return texts;
  };

  /** What is stored now, or null when there is nothing or it cannot be read. */
  const read = (base: string): Texts | null => {
    try {
      const looseBefore = seenIn === base ? new Map([...loose].map((row) => [row, seen.get(row) ?? ''])) : new Map();
      const { texts, keyed, list } = look(base);
      if (!list && texts.size === 0) return null;
      if (list && !list.marked) {
        for (const [row, text] of looseBefore) if (!seen.has(row)) seen.set(row, text);
        for (const row of looseBefore.keys()) loose.add(row);
        return takeOlder(base, list.texts, keyed);
      }
      if (loose.size > 0) {
        const { finished } = readNotes();
        for (const row of finished) if (loose.has(row)) texts.delete(row);
      }
      return texts;
    } catch {
      return null;
    }
  };

  const reportLost = (texts: Texts): void =>
    reportNotStored(name, [...texts.keys()].filter((row) => !seen.has(row)).length);

  const write = (lists: Lists<K>): void => {
    if (isPersistenceSuppressed()) return;
    const texts = toTexts(lists);
    const base = getTenantKey(name);
    if (base) {
      if (seenIn !== base) look(base);
      const before = seen;
      const wasLoose = loose;
      const gone = [...before.keys()].filter((row) => !texts.has(row));
      writeRows(base, texts, gone, (row) => before.get(row) !== texts.get(row) || wasLoose.has(row));
      if (gone.length > 0) {
        const notes = readNotes();
        writeNotes({ ...notes, finished: [...new Set([...notes.finished, ...gone])] });
      }
    }
    reportLost(texts);
  };

  /**
   * Tabs hear of every key that comes or goes. Only a change of their own makes
   * room, or two tabs with nothing left would answer each other for ever.
   */
  const readLatest = (): void => {
    const base = getTenantKey(name);
    if (!base) return;
    makesRoom = false;
    try {
      takeLatest(base);
    } finally {
      makesRoom = true;
    }
  };

  const takeLatest = (base: string): void => {
    const switched = seenIn !== null && seenIn !== base;
    const before: Texts = seenIn === base ? new Map(seen) : new Map();
    const stored = read(base);
    // A sign-out in another tab empties the browser's storage, key by key. This
    // tab keeps what it has and stores it again with its next change.
    if (!stored || readTenantItem(name) === null) return;

    const state = store().getState();
    const own = new Map<string, Row>(
      switched ? [] : keys.flatMap((list) => state[list].map((row) => [`${list}:${row.id}`, row] as const))
    );
    let refused = false;
    const merged = Object.fromEntries(keys.map((list) => [list, [] as Row[]])) as Lists<K>;
    const add = (key: string, row: Row): number => merged[key.slice(0, key.indexOf(':')) as K].push(row);
    for (const [key, text] of stored) {
      const row = own.get(key);
      const isSame = row !== undefined && JSON.stringify(row) === text;
      // Stored as this tab last saw it, so the difference is a change of its
      // own that the browser refused.
      const isAhead = row !== undefined && !isSame && before.get(key) === text;
      refused ||= isAhead;
      add(key, row && (isSame || isAhead) ? row : (JSON.parse(text) as Row));
    }
    // For the same reason a row that was never stored is not taken as removed.
    for (const [key, row] of own) {
      if (stored.has(key) || before.has(key)) continue;
      refused = true;
      add(key, row);
    }
    const isChanged = keys.some(
      (list) => merged[list].length !== state[list].length || merged[list].some((row, i) => row !== state[list][i])
    );
    if (isChanged) withPersistenceSuppressed(() => store().setState(merged));
    if (refused) write(merged);
    else reportNotStored(name, 0);
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('storage', (event) => {
      if (event.newValue === null && (event.key === null || event.key === seenIn)) {
        seen = new Map();
        loose = new Set();
      }
      if (event.key?.startsWith(`${name}:`)) readLatest();
    });
  }

  return {
    storage: {
      getItem: () => {
        const base = getTenantKey(name);
        const texts = base && read(base);
        reportNotStored(name, 0);
        return texts ? { state: toLists(texts), version: 0 } : null;
      },
      setItem: (_name, { state }: StorageValue<unknown>) => write(state as Lists<K>),
      removeItem: () => write(toLists(new Map())),
    },
    readLatest,
    onLatest: (create) => (set, get) =>
      create((change) => {
        readLatest();
        set(change);
      }, get),
  };
}

/** Whether the browser took it: a full storage refuses without a word. */
function put(name: string, text: string, scope: { getScopeParts: () => string[] }): boolean {
  writeTenantItem(name, text, scope);
  return readTenantItem(name, scope) === text;
}

function addedAt(text: string): string {
  return (JSON.parse(text) as Row).queuedAt ?? '';
}

function hash(text: string): string {
  let value = 5381;
  for (let i = 0; i < text.length; i += 1) value = (value * 33) ^ text.charCodeAt(i);
  return (value >>> 0).toString(36);
}

interface StoredList {
  texts: Texts;
  /** Written by a version that knows the row keys. */
  marked: boolean;
  loose: Set<string>;
}

function parseList<K extends string>(text: string | null, keys: readonly K[]): StoredList | null {
  const value = JSON.parse(text ?? 'null') as {
    state?: Partial<Record<K, unknown>>;
    rows?: unknown;
    loose?: true | number[];
  } | null;
  if (!value?.state) return null;
  const { state, loose } = value;
  const rows = keys.flatMap((key) => {
    const list = state[key];
    return Array.isArray(list) ? (list as Row[]).map((row) => [`${key}:${row.id}`, JSON.stringify(row)] as const) : [];
  });
  const places = new Set(Array.isArray(loose) ? loose : []);
  return {
    texts: new Map(rows),
    marked: value.rows === true,
    loose: new Set(rows.filter((_, place) => loose === true || places.has(place)).map(([row]) => row)),
  };
}
