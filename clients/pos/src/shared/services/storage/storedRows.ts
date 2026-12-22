import { getTenantKey, readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import type { posBusinessStorage } from './posTenantStorage';

export interface Row {
  id: string;
  queuedAt?: string;
  status?: string;
  /** Goes up with every try to send, so the higher one is the later version of a row. */
  retries?: number;
  serverOrderId?: string;
}

export type Lists<K extends string> = Record<K, Row[]>;

/** Rows as they are stored, by "list:id". */
export type Texts = Map<string, string>;

export interface Stored {
  /** Every readable row. While the list is from an older version, only those with a key. */
  rows: Texts;
  /** The rows that have a key, also one that cannot be read. */
  keys: Set<string>;
  /** Rows whose only copy is in the list. */
  onlyInList: Texts;
  /** The list of a tab on an older version, if such a tab wrote it last. */
  older: Texts | null;
  hasList: boolean;
  /** Rows that were removed on purpose, the latest last. They never come back. */
  finished: string[];
}

/** More than any till has waiting, at about 20 characters each. */
const FINISHED_KEPT = 2000;
const FINISHED = { getScopeParts: () => ['finished'] };

const scopeOf = (row: string): { getScopeParts: () => string[] } => {
  const split = row.indexOf(':');
  return { getScopeParts: () => [row.slice(0, split), row.slice(split + 1)] };
};

export const parseRow = (text: string): Row => JSON.parse(text) as Row;

function parse<T>(text: string | null): T | null {
  try {
    return JSON.parse(text ?? 'null') as T | null;
  } catch {
    return null;
  }
}

/**
 * How the rows of one store are kept, so that tabs do not write over each other:
 *
 * - Each row has a key of its own. Where there is one, it is right.
 * - The whole list is written next to it, for a version from before the row
 *   keys. In a storage without room for both it holds only the rows whose own
 *   key did not fit; `loose` names those by their place.
 * - A list of its own says which rows are finished.
 *
 * A list without the `rows` mark was written by such an older version.
 */
export function storedRows<K extends string>(whole: typeof posBusinessStorage, name: string, lists: readonly K[]) {
  const put = (text: string, scope: { getScopeParts: () => string[] }): boolean => {
    writeTenantItem(name, text, scope);
    return readTenantItem(name, scope) === text;
  };

  const toLists = (texts: Texts): Lists<K> => {
    const rows = Object.fromEntries(lists.map((list) => [list, [] as Row[]])) as Lists<K>;
    for (const [row, text] of texts) rows[row.slice(0, row.indexOf(':')) as K].push(parseRow(text));
    return rows;
  };

  // Fresh postings need positive evidence of an empty queue. A read error
  // must not look like an absent row, even if normal recovery can continue.
  const readItem = (strict: boolean, scope?: { getScopeParts: () => string[] }) => {
    if (!strict) return readTenantItem(name, scope);
    const key = getTenantKey(name, scope?.getScopeParts());
    if (!key) throw new Error('Missing queue scope');
    return window.localStorage.getItem(key);
  };

  const readList = (strict: boolean): { texts: Texts; loose: Set<string>; marked: boolean } | null => {
    const raw = readItem(strict);
    const value = parse<{ state?: Partial<Record<K, Row[]>>; rows?: boolean; loose?: true | number[] }>(raw);
    if (strict && raw !== null && lists.some(list => !Array.isArray(value?.state?.[list]) ||
        value?.state?.[list]?.some(row => !row?.id))) throw new Error('Invalid stored queue');
    if (!value?.state) return null;
    const { state, loose } = value;
    const texts: Texts = new Map(
      lists.flatMap((list) => (state[list] ?? []).map((row) => [`${list}:${row.id}`, JSON.stringify(row)] as const))
    );
    const places = new Set(Array.isArray(loose) ? loose : []);
    return {
      texts,
      loose: new Set([...texts.keys()].filter((_, place) => loose === true || places.has(place))),
      marked: value.rows === true,
    };
  };

  const read = (strict = false): Stored => {
    const prefix = `${getTenantKey(name)}:`;
    const keys = new Set<string>();
    const own: Texts = new Map();
    for (let i = 0; i < window.localStorage.length; i += 1) {
      const key = window.localStorage.key(i) ?? '';
      const row = key.startsWith(prefix) ? key.slice(prefix.length) : '';
      if (!lists.some((list) => row.startsWith(`${list}:`))) continue;
      keys.add(row);
      const text = readItem(strict, scopeOf(row));
      const id = parse<Row>(text)?.id;
      if (strict && (!id || row.slice(row.indexOf(':') + 1) !== id)) throw new Error('Invalid queue row');
      if (text && id) own.set(row, text);
    }

    const list = readList(strict);
    const rawFinished = readItem(strict, FINISHED);
    const done = parse<string[]>(rawFinished);
    if (strict && rawFinished !== null && (!Array.isArray(done) || done.some(id => typeof id !== 'string'))) {
      throw new Error('Invalid completed queue rows');
    }
    const finished = done ?? [];
    const rows: Texts = new Map();
    const onlyInList: Texts = new Map();
    for (const [row, text] of list?.texts ?? []) {
      const isOnlyHere = !own.has(row) && (!list?.marked || list.loose.has(row) || keys.has(row));
      if (isOnlyHere) onlyInList.set(row, text);
      if (list?.marked && (own.has(row) || isOnlyHere)) rows.set(row, own.get(row) ?? text);
    }
    for (const [row, text] of own) rows.set(row, text);
    for (const row of finished) rows.delete(row);
    return { rows, keys, onlyInList, older: list && !list.marked ? list.texts : null, hasList: list !== null, finished };
  };

  const putList = (texts: Texts, withoutKey: Texts): boolean => {
    const places = [...texts.keys()].flatMap((row, place) => (withoutKey.has(row) ? [place] : []));
    const value = {
      state: toLists(texts),
      version: 0,
      rows: true,
      ...(places.length > 0 ? { loose: places.length === texts.size ? (true as const) : places } : {}),
    };
    whole?.setItem(name, value);
    return readTenantItem(name) === JSON.stringify(value);
  };

  /** Stores `texts` as everything there is. What does not fit is not stored, and nothing stored is lost for it. */
  const write = (stored: Stored, texts: Texts): void => {
    const withoutKey: Texts = new Map();
    for (const [row, text] of texts) {
      if (stored.rows.get(row) === text && !stored.onlyInList.has(row)) continue;
      if (!put(text, scopeOf(row))) withoutKey.set(row, text);
    }

    let listed = withoutKey;
    if (!putList(texts, withoutKey) && !putList(withoutKey, withoutKey)) {
      listed = new Map([...stored.onlyInList].filter(([row]) => withoutKey.has(row)));
      putList(listed, listed);
      for (const [row, text] of withoutKey) {
        const more = new Map(listed).set(row, text);
        if (putList(more, more)) listed = more;
      }
    }
    // The key has an earlier version, and a key is right where there is one.
    for (const [row, text] of withoutKey) {
      if (stored.keys.has(row) && listed.get(row) === text) removeRow(row);
    }
  };

  /** Adds rows that are not stored yet, and changes nothing that another tab has stored. */
  const add = (stored: Stored, texts: Texts): void => {
    const added = [...texts].filter(([row, text]) => stored.rows.get(row) !== text && put(text, scopeOf(row)));
    if (added.length === 0) return;
    const withoutKey = new Map([...texts].filter(([row, text]) => readTenantItem(name, scopeOf(row)) !== text));
    if ([...withoutKey].every(([row, text]) => stored.rows.get(row) === text)) putList(texts, withoutKey);
  };

  const removeRow = (row: string): void => removeTenantItem(name, scopeOf(row));

  const writeFinished = (finished: string[]): boolean =>
    put(JSON.stringify([...new Set(finished)].slice(-FINISHED_KEPT)), FINISHED);

  return { read, write, add, removeRow, writeFinished, toLists };
}
