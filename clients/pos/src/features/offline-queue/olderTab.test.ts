import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { closeAllTabs, leaveRoom, shareStorageBetweenTabs } from '../../test/__tests__/browserStorage';
import { openOlderTab } from '../../test/olderTill';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import type { OfflineQueuedOrder } from '../../shared/types/pos';

const STORED = 'pos-offline-queue:101';

/** The queue as a tab on this version loads it. */
async function openTab() {
  vi.resetModules();
  const { useOfflineQueueStore } = await import('../../shared/stores/offlineQueueStore');
  await useOfflineQueueStore.persist.rehydrate();
  return {
    store: useOfflineQueueStore,
    sale: (notes: string) => useOfflineQueueStore.getState().enqueue({ sessionId: '10', items: [], notes }),
    sales: () => useOfflineQueueStore.getState().queue.map((q) => q.order.notes),
    find: (notes: string) => useOfflineQueueStore.getState().queue.find((q) => q.order.notes === notes),
  };
}

const olderSale = (notes: string, size = 0): OfflineQueuedOrder => ({
  id: `oq_${notes}`,
  businessId: '101',
  locationId: 4,
  sessionId: 10,
  userId: '7',
  order: { sessionId: '10', items: [], notes, pad: 'x'.repeat(size) } as OfflineQueuedOrder['order'],
  queuedAt: `2026-12-16T09:00:${notes.padStart(2, '0')}.000Z`,
  retries: 0,
  status: 'pending',
  tender: { paymentMethod: 'cash', amountPaid: 8, localOrderId: notes },
  idempotencyKey: `key-${notes}`,
});

const storeOlder = (...queue: OfflineQueuedOrder[]): void =>
  window.localStorage.setItem(STORED, JSON.stringify({ state: { queue }, version: 0 }));

/** Takes a sale in a tab on the version before. */
const take = (older: Awaited<ReturnType<typeof openOlderTab>>, notes: string): string =>
  older.getState().enqueue({ sessionId: '10', items: [], notes }).id;

const told = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));

const numbers = (count: number): string[] => Array.from({ length: count }, (_, i) => String(i));

beforeEach(() => {
  clearTestBusinessToken();
  setTestBusinessToken(101);
  shareStorageBetweenTabs();
});

afterEach(() => {
  closeAllTabs();
  vi.restoreAllMocks();
  clearTestBusinessToken();
});

describe('next to a tab that is still on the version before', () => {
  it('keeps its sales when that tab stores a queue without them', async () => {
    const older = await openOlderTab();
    const tab = await openTab();
    tab.sale('1');
    tab.sale('2');
    older.getState().setOnline(false);
    await told();
    expect(tab.sales()).toEqual(['1', '2']);
    expect((await openTab()).sales()).toEqual(['1', '2']);
  });

  it('keeps them too when it was closed while that tab stored its queue', async () => {
    const older = await openOlderTab();
    const tab = await openTab();
    tab.sale('1');
    tab.sale('2');
    await told();
    closeAllTabs();
    older.getState().setOnline(false);
    expect((await openTab()).sales()).toEqual(['1', '2']);
  });

  it('takes over a sale that tab takes, and what became of one it sends', async () => {
    storeOlder(olderSale('1'), olderSale('2'));
    const older = await openOlderTab();
    const tab = await openTab();
    tab.sale('mine');
    take(older, '3');
    await told();
    expect(tab.sales().sort()).toEqual(['1', '2', '3', 'mine']);
    older.getState().retry('oq_1');
    await told();
    expect(tab.find('1')).toMatchObject({ status: 'syncing', retries: 1 });
    older.getState().markFailed('oq_1', 'Out of stock');
    await told();
    expect(tab.find('1')).toMatchObject({ status: 'failed', lastError: 'Out of stock' });
  });

  it('asks about a sale that tab sends or clears, and keeps the one it never had', async () => {
    storeOlder(olderSale('1'), olderSale('2'), olderSale('3'));
    const older = await openOlderTab();
    const tab = await openTab();
    tab.sale('mine');
    older.getState().retry('oq_1');
    older.getState().markSynced('oq_1');
    await told();
    older.getState().clear();
    await told();
    tab.store.getState().requeueStalled();
    const asked = { status: 'failed', unanswered: true };
    for (const notes of ['1', '2', '3']) expect(tab.find(notes)).toMatchObject(asked);
    expect(tab.find('mine')).toMatchObject({ status: 'pending' });
    for (const notes of ['1', '2', '3']) tab.store.getState().markSynced(`oq_${notes}`);
    older.getState().setOnline(false);
    await told();
    expect((await openTab()).sales()).toEqual(['mine']);
  });

  it('keeps the sales of a second one that was reloaded into this version', async () => {
    const first = await openOlderTab();
    const second = await openOlderTab();
    take(second, '1');
    take(second, '2');
    const tab = await openTab();
    expect(tab.sales()).toEqual(['1', '2']);
    first.getState().setOnline(false);
    await told();
    expect(tab.sales()).toEqual(['1', '2']);
    expect((await openTab()).sales()).toEqual(['1', '2']);
  });

  it('keeps a sale that tab was closed over, when another one stores its queue', async () => {
    const first = await openOlderTab();
    const second = await openOlderTab();
    const id = take(second, '1');
    const tab = await openTab();
    second.getState().retry(id);
    await told();
    first.getState().setOnline(false);
    await told();
    tab.store.getState().requeueStalled();
    expect(tab.find('1')).toMatchObject({ status: 'failed', unanswered: true });
  });

  it('does not let an old copy make a failed sale wait again', async () => {
    const first = await openOlderTab();
    const id = take(first, '1');
    const second = await openOlderTab();
    const tab = await openTab();
    first.getState().retry(id);
    first.getState().markFailed(id, 'Failed to fetch', true);
    await told();
    second.getState().setOnline(false);
    await told();
    expect(tab.find('1')).toMatchObject({ status: 'failed', unanswered: true });
  });

  it.each([
    ['before it has an answer', undefined],
    ['once the server has the order', '501'],
  ])('does not send a sale again that tab is sending, after this one was refused it: %s', async (_name, orderId) => {
    storeOlder(olderSale('1'));
    const older = await openOlderTab();
    const tab = await openTab();
    tab.store.getState().retry('oq_1');
    tab.store.getState().markWaiting('oq_1', 'refused', { failedAttempts: 1 });
    older.getState().retry('oq_1');
    if (orderId) older.getState().recordServerOrderId('oq_1', orderId);
    await told();
    expect(tab.find('1')).toMatchObject({ status: 'syncing', retries: 1 });
    expect(tab.find('1')?.serverOrderId).toBe(orderId);
  });

  it('takes over the order id from that tab for a sale this one has tried more often', async () => {
    storeOlder(olderSale('1'));
    const older = await openOlderTab();
    const tab = await openTab();
    for (let i = 0; i < 2; i += 1) {
      tab.store.getState().retry('oq_1');
      tab.store.getState().markWaiting('oq_1', 'refused', { failedAttempts: 1 });
    }
    older.getState().retry('oq_1');
    older.getState().recordServerOrderId('oq_1', '501');
    await told();
    expect(tab.find('1')).toMatchObject({ serverOrderId: '501', retries: 2 });
  });

  it('puts a sale that version may have sent to the cashier after a rollback', async () => {
    const before = await openTab();
    for (const notes of ['1', '2', '3']) before.sale(notes);
    closeAllTabs();
    const older = await openOlderTab();
    for (const { id } of older.getState().queue.slice(0, 2)) {
      older.getState().retry(id);
      older.getState().markSynced(id);
    }
    closeAllTabs();
    const after = await openTab();
    after.store.getState().requeueStalled();
    expect(after.find('1')).toMatchObject({ status: 'failed', unanswered: true });
    expect(after.find('2')).toMatchObject({ status: 'failed', unanswered: true });
    expect(after.find('3')).toMatchObject({ status: 'pending' });
  });

  it('does not take back a sale it has sent itself', async () => {
    storeOlder(olderSale('1'), olderSale('2'));
    const older = await openOlderTab();
    const tab = await openTab();
    tab.store.getState().markSynced('oq_1');
    await told();
    older.getState().setOnline(false);
    await told();
    expect(tab.sales()).toEqual(['2']);
    older.getState().retry('oq_1');
    await told();
    expect(tab.sales()).toEqual(['2']);
    older.getState().retry('oq_2');
    await told();
    expect((await openTab()).sales()).toEqual(['2']);
  });

  it('keeps what it knows about a sale that tab has an older copy of', async () => {
    storeOlder(olderSale('1'), olderSale('2'));
    const older = await openOlderTab();
    const tab = await openTab();
    tab.store.getState().recordServerOrderId('oq_1', '501');
    tab.store.getState().markFailed('oq_2', 'Failed to fetch', true);
    await told();
    older.getState().setOnline(false);
    await told();
    expect(tab.find('1')).toMatchObject({ serverOrderId: '501' });
    expect(tab.find('2')).toMatchObject({ status: 'failed', unanswered: true });
    older.getState().retry('oq_1');
    await told();
    expect(tab.find('1')).toMatchObject({ serverOrderId: '501', status: 'syncing' });
  });
});

describe('a storage that is nearly full', () => {
  const forty = numbers(40).map((n) => olderSale(n, 400));

  it('keeps every sale of the version before, and the next one', async () => {
    storeOlder(...forty);
    leaveRoom(6000);
    const tab = await openTab();
    expect(tab.sales()).toEqual(numbers(40));
    tab.sale('new');
    await told();
    expect((await openTab()).sales()).toEqual([...numbers(40), 'new']);
  });

  it('keeps them in two tabs that both change the queue', async () => {
    storeOlder(...forty);
    leaveRoom(6000);
    const a = await openTab();
    const b = await openTab();
    a.sale('from A');
    await told();
    b.sale('from B');
    await told();
    a.store.getState().markSynced('oq_0');
    b.store.getState().markSynced('oq_39');
    await told();
    const left = [...numbers(39).slice(1), 'from A', 'from B'];
    expect(a.sales().sort()).toEqual([...left].sort());
    expect(b.sales().sort()).toEqual([...left].sort());
    expect((await openTab()).sales().sort()).toEqual([...left].sort());
  });

  it('keeps them when hardly a character is left', async () => {
    storeOlder(...forty);
    leaveRoom(10);
    const a = await openTab();
    const b = await openTab();
    expect(b.sales()).toEqual(numbers(40));
    a.store.getState().markSynced('oq_0');
    await told();
    expect(a.sales()).toEqual(numbers(40).slice(1));
    expect(b.sales()).toEqual(numbers(40).slice(1));
    b.sale('new');
    await told();
    expect((await openTab()).sales()).toEqual([...numbers(40).slice(1), 'new']);
  });

  it('keeps the order id of a sale it could not store when another tab changes the queue', async () => {
    const a = await openTab();
    const first = a.sale('1');
    const b = await openTab();
    const second = b.sale('2');
    await told();
    leaveRoom(0);
    a.store.getState().recordServerOrderId(first.id, '501'.repeat(400));
    expect(a.find('1')?.serverOrderId).toBeTruthy();
    b.store.getState().retry(second.id);
    await told();
    expect(a.find('1')?.serverOrderId).toBeTruthy();
    expect(a.find('2')?.status).toBe('syncing');
  });

  it('keeps in each tab what could not be stored, and stores it once there is room', async () => {
    const a = await openTab();
    const first = a.sale('x'.repeat(3000));
    const b = await openTab();
    leaveRoom(0);
    a.sale('from A');
    b.sale('from B');
    await told();
    expect(a.sales()).toContain('from A');
    expect(b.sales()).toContain('from B');
    a.store.getState().markSynced(first.id);
    await told();
    expect(a.sales().sort()).toEqual(['from A', 'from B']);
    expect(b.sales().sort()).toEqual(['from A', 'from B']);
    expect((await openTab()).sales().sort()).toEqual(['from A', 'from B']);
  });

  it('keeps its own sales next to a tab on the version before', async () => {
    storeOlder(...forty);
    const older = await openOlderTab();
    leaveRoom(6000);
    const tab = await openTab();
    tab.sale('mine');
    await told();
    older.getState().retry('oq_3');
    await told();
    expect(tab.sales().sort()).toEqual([...numbers(40), 'mine'].sort());
    expect(tab.find('3')).toMatchObject({ status: 'syncing' });
    expect((await openTab()).sales()).toHaveLength(41);
  });
});

describe('a storage that is not as this tab expects', () => {
  const keysOf = (business: number): string[] =>
    Array.from({ length: window.localStorage.length }, (_, i) => window.localStorage.key(i) ?? '').filter((key) =>
      key.startsWith(`pos-offline-queue:${business}:queue:`)
    );

  it('loses no sale when the list is missing and a tab changes something before it has loaded', async () => {
    const before = await openTab();
    before.sale('1');
    before.sale('2');
    closeAllTabs();
    window.localStorage.removeItem(STORED);
    vi.resetModules();
    const { useOfflineQueueStore } = await import('../../shared/stores/offlineQueueStore');
    useOfflineQueueStore.getState().setOnline(true);
    expect(keysOf(101)).toHaveLength(2);
    expect((await openTab()).sales()).toEqual(['1', '2']);
  });

  it('shows and takes sales next to one that cannot be read', async () => {
    const before = await openTab();
    for (const notes of ['1', '2', '3']) before.sale(notes);
    await told();
    closeAllTabs();
    const [broken] = keysOf(101);
    window.localStorage.setItem(broken, '{broken');
    const tab = await openTab();
    tab.sale('new');
    await told();
    expect((await openTab()).sales()).toEqual(['1', '2', '3', 'new']);
    closeAllTabs();
    window.localStorage.removeItem(STORED);
    window.localStorage.setItem(broken, '{broken');
    const without = await openTab();
    without.sale('newer');
    expect(without.sales()).toHaveLength(4);
    expect(keysOf(101)).toContain(broken);
  });

  it.each([
    ['nothing waits', false],
    ['a sale waits', true],
  ])('stores no sale of one business under another, where %s', async (_name, hasSale) => {
    clearTestBusinessToken();
    setTestBusinessToken(202);
    if (hasSale) (await openTab()).sale('of 202');
    closeAllTabs();
    clearTestBusinessToken();
    setTestBusinessToken(101);
    const tab = await openTab();
    tab.sale('of 101');
    clearTestBusinessToken();
    setTestBusinessToken(202);
    // The tab has a copy of this module of its own, with the business it has loaded.
    (await import('@voxire/api')).forgetBusinessContext();
    tab.store.getState().setOnline(false);
    tab.store.getState().setOnline(true);
    expect(keysOf(202)).toHaveLength(hasSale ? 1 : 0);
    tab.sale('new');
    expect((await openTab()).sales()).toEqual(hasSale ? ['of 202', 'new'] : ['new']);
    expect(keysOf(101)).toHaveLength(1);
  });

  it('keeps the order id of a sale that two tabs changed while one could not store', async () => {
    const a = await openTab();
    const { id } = a.sale('1');
    const b = await openTab();
    leaveRoom(0);
    a.store.getState().recordServerOrderId(id, '501');
    expect(a.find('1')?.serverOrderId).toBe('501');
    b.store.getState().retry(id);
    await told();
    expect(a.find('1')).toMatchObject({ serverOrderId: '501', status: 'syncing' });
    leaveRoom(1000);
    a.store.getState().setOnline(true);
    await told();
    expect(b.find('1')).toMatchObject({ serverOrderId: '501' });
  });
});
