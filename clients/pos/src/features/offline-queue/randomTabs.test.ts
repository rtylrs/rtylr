import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { openOlderTab } from '../../test/olderTill';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

/**
 * Tabs of one till, on this version and on the one before, take, send, clear
 * and reload at random over one storage that is empty, nearly full or full.
 * Each browser tab hears of a change later, in the order the changes were made.
 *
 * What an open tab on the older version does wrong by itself is left out: it
 * sends only what is still waiting and never at the same time as another tab,
 * and other tabs hear of each of its changes, because it fits into the storage
 * and no other tab of that version writes over it in the same moment.
 *
 * To look for more: RANDOM_TABS_FROM=1 RANDOM_TABS_RUNS=1000 pnpm exec vitest run randomTabs
 */
const FROM = Number(process.env.RANDOM_TABS_FROM ?? 1);
const RUNS = Number(process.env.RANDOM_TABS_RUNS ?? 25);
const STEPS = 50;
const ENDLESS = 3000;

type Change = { by: number; key: string; newValue: string | null };
type NewStore = typeof import('../../shared/stores/offlineQueueStore').useOfflineQueueStore;

interface Tab {
  id: number;
  isOlder: boolean;
  /** The older store has all of this but `latest`. */
  store: NewStore;
  notStored: () => string[];
  heard: ((event: Event) => void)[];
  unheard: Change[];
}

let tabs: Tab[] = [];
let active: Pick<Tab, 'id' | 'heard'> = { id: -1, heard: [] };
let room = Infinity;
let nextId = 0;

const size = (): number =>
  Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i) ?? '').reduce(
    (sum, key) => sum + key.length + (localStorage.getItem(key)?.length ?? 0),
    0
  );

function shareOneStorage(): void {
  const listen = window.addEventListener.bind(window);
  vi.spyOn(window, 'addEventListener').mockImplementation((type: string, heard: EventListenerOrEventListenerObject) => {
    if (type === 'storage') active.heard.push(heard as (event: Event) => void);
    else if (type !== 'online' && type !== 'offline') listen(type, heard);
  });
  const tell = (key: string, newValue: string | null): void =>
    tabs.forEach((tab) => tab.id !== active.id && tab.unheard.push({ by: active.id, key, newValue }));
  const { setItem, removeItem } = localStorage;
  vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    const old = localStorage.getItem(key);
    const grows = value.length + (old === null ? key.length : -old.length);
    if (grows > 0 && size() + grows > room) throw new DOMException('Full', 'QuotaExceededError');
    setItem.call(localStorage, key, value);
    if (old !== value) tell(key, value);
  });
  vi.spyOn(localStorage, 'removeItem').mockImplementation((key) => {
    if (localStorage.getItem(key) === null) return;
    removeItem.call(localStorage, key);
    tell(key, null);
  });
}

async function openTab(isOlder: boolean): Promise<Tab> {
  const id = nextId++;
  const heard: Tab['heard'] = [];
  active = { id, heard };
  if (isOlder) {
    const store = (await openOlderTab()) as unknown as NewStore;
    return { id, isOlder, store, heard, unheard: [], notStored: () => [] };
  }
  vi.resetModules();
  const { useOfflineQueueStore: store } = await import('../../shared/stores/offlineQueueStore');
  const { useQueueWarningStore } = await import('../../shared/stores/queueWarningStore');
  await store.persist.rehydrate();
  return { id, isOlder, store, heard, unheard: [], notStored: () => Object.values(useQueueWarningStore.getState().notStored).flat() };
}

/** Tells `tab` of up to `count` changes. */
function hear(tab: Tab, count: number): void {
  for (const change of tab.unheard.splice(0, count)) {
    active = tab;
    tab.heard.forEach((heard) => heard(new StorageEvent('storage', change)));
  }
}

/** True when the tabs keep answering each other. */
function hearAll(): boolean {
  for (let count = 0; count < ENDLESS; count += 1) {
    const tab = tabs.find(({ unheard }) => unheard.length > 0);
    if (!tab) return false;
    hear(tab, 1);
  }
  return true;
}

const random = (seed: number) => {
  let state = Math.floor(seed * 7919);
  return (below = 1): number => {
    state = (state * 1103515245 + 12345) & 0x7fffffff;
    return (state / 0x80000000) * below;
  };
};

async function run(seed: number, withOlder: boolean): Promise<string[]> {
  localStorage.clear();
  nextId = 0;
  tabs = [];
  room = Infinity;
  const next = random(seed);
  // The ids and times of the sales too, so that a seed always gives the same run.
  const nextForIds = random(seed + 0.5);
  vi.spyOn(Math, 'random').mockImplementation(nextForIds);
  vi.setSystemTime(Date.UTC(2026, 11, 17, 9));
  const pick = <T>(from: T[]): T => from[Math.floor(next(from.length))];
  const wrong: string[] = [];

  const waiting = new Set<string>();
  const done = new Set<string>();
  /** The orders the server has, by sale. */
  const orders = new Map<string, number>();
  const excused = new Set<string>();
  let sending: { tab: Tab; id: string; step: number } | null = null;

  const queueOf = (tab: Tab) => tab.store.getState().queue;
  const isStored = (id: string): boolean =>
    Array.from({ length: localStorage.length }, (_, i) => localStorage.getItem(localStorage.key(i) ?? '') ?? '').some((text) =>
      text.includes(`"${id}"`)
    );

  /** This tab does the next thing. */
  const turnTo = (tab: Tab): void => {
    active = tab;
    if (tab.isOlder) room = Math.max(room, size() + JSON.stringify(queueOf(tab)).length + 1000);
  };

  const startSend = (tab: Tab, id: string): void => {
    tab.store.getState().retry(id);
    sending = { tab, id, step: 0 };
  };

  const order = (id: string): void => {
    orders.set(id, (orders.get(id) ?? 0) + 1);
    if ((orders.get(id) ?? 0) > 1) wrong.push(`${id} ordered twice`);
  };

  const finish = (tab: Tab, id: string): void => {
    tab.store.getState().markSynced(id);
    waiting.delete(id);
    done.add(id);
  };

  /** The next thing that happens to the sale being sent. */
  const continueSend = (smoothly = false): void => {
    if (!sending) return;
    const { tab, id, step } = sending;
    turnTo(tab);
    const state = tab.store.getState();
    const entry = state.queue.find((q) => q.id === id);
    if (step === 0 && !entry?.serverOrderId) {
      const luck = smoothly ? 1 : next();
      if (luck < 0.1) {
        state.markWaiting(id, 'refused', { failedAttempts: 1 });
        sending = null;
        return;
      }
      order(id);
      if (luck < 0.2) {
        state.markFailed(id, 'Failed to fetch', true);
        sending = null;
        return;
      }
      state.recordServerOrderId(id, `server-${id}`);
      sending.step = 1;
      return;
    }
    finish(tab, id);
    sending = null;
  };

  /** One pass takes the oldest waiting sale. The cashier looks at one without an answer before sending it again. */
  const send = (tab: Tab): boolean => {
    const state = tab.store.getState();
    state.requeueStalled();
    const entry = queueOf(tab).find((q) => q.status === 'pending' && !(tab.isOlder && orders.has(q.id)));
    if (entry) {
      startSend(tab, entry.id);
      return true;
    }
    const failed = queueOf(tab).find((q) => q.status === 'failed');
    if (!failed) return false;
    if (orders.has(failed.id) && !failed.serverOrderId) finish(tab, failed.id);
    else if (!tab.isOlder || !orders.has(failed.id)) startSend(tab, failed.id);
    else return false;
    return true;
  };

  const reload = async (tab: Tab): Promise<void> => {
    hear(tab, Infinity);
    const lost = tab.isOlder ? queueOf(tab).map((q) => q.id).filter((id) => !isStored(id)) : tab.notStored();
    lost.forEach((id) => excused.add(id));
    if (sending?.tab === tab) sending = null;
    tabs = tabs.filter((open) => open !== tab);
    tabs.push(await openTab(tab.isOlder));
  };

  tabs.push(await openTab(withOlder), await openTab(false));
  if (next() < 0.5) tabs.push(await openTab(withOlder && next() < 0.5));
  if (next() < 0.7) room = size() + Math.floor(next(12_000));

  for (let i = 0; i < STEPS; i += 1) {
    const tab = pick(tabs);
    turnTo(tab);
    const what = next();
    vi.advanceTimersByTime(1000);
    if (what < 0.35) {
      const { id } = tab.store.getState().enqueue({ sessionId: '10', items: [], notes: 'n'.repeat(Math.floor(next(400))) });
      waiting.add(id);
    } else if (what < 0.7) {
      if (sending) continueSend();
      else send(tab);
    } else if (what < 0.75) {
      const sale = pick(queueOf(tab).filter((q) => q.id !== sending?.id));
      if (sale && !tab.isOlder) finish(tab, sale.id);
    } else if (what < 0.85) {
      for (const each of tabs) {
        turnTo(each);
        each.store.getState().setOnline(next() < 0.5);
      }
    } else if (what < 0.9) await reload(tab);
    else if (what < 0.95) room = size() + (next() < 0.3 ? 0 : Math.floor(next(6000)));
    for (const each of tabs) hear(each, tab.isOlder ? Infinity : Math.floor(next(12)));
  }

  if (hearAll()) return ['no end to the answers'];
  while (sending) continueSend(true);
  tabs = tabs.filter((tab) => !tab.isOlder);
  if (hearAll()) return ['no end to the answers'];
  for (const tab of tabs) tab.notStored().forEach((id) => excused.add(id));
  const open = new Set(tabs.flatMap(queueOf).map((q) => q.id));
  for (const id of waiting) if (!open.has(id) && !excused.has(id)) wrong.push(`${id} lost`);
  const last = await openTab(false);
  tabs = [last];
  room = Infinity;
  const left = new Set(queueOf(last).map((q) => q.id));
  for (const id of waiting) if (!left.has(id) && !excused.has(id)) wrong.push(`${id} lost by a reload`);
  for (const sale of queueOf(last)) {
    // What a tab on the older version finished may stay as a question for the cashier. With its order id
    // it may also wait: only the charge is sent again, and the server answers that the order is paid.
    const isSafe = withOlder && (sale.status !== 'pending' || Boolean(sale.serverOrderId));
    if (done.has(sale.id) && !isSafe) wrong.push(`${sale.id} came back as ${sale.status}`);
  }
  active = last;
  for (let i = 0; i < 500 && send(last); i += 1) while (sending) continueSend(true);
  if (queueOf(last).length > 0) wrong.push('not everything could be sent');
  return wrong;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  clearTestBusinessToken();
  setTestBusinessToken(101);
  shareOneStorage();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  clearTestBusinessToken();
});

describe('tabs that do things at random', () => {
  it.each([
    ['on this version', false],
    ['next to a tab on the version before', true],
  ])('lose no sale, send none twice and come to rest: %s', async (_name, withOlder) => {
    const wrong: Record<number, string[]> = {};
    for (let seed = FROM; seed < FROM + RUNS; seed += 1) {
      const found = await run(seed, withOlder);
      if (found.length > 0) wrong[seed] = found;
    }
    expect(wrong).toEqual({});
  }, 60_000 + RUNS * 2000);
});
