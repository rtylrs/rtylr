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

  it('takes over a sale that tab takes, sends or clears', async () => {
    storeOlder(olderSale('1'), olderSale('2'));
    const older = await openOlderTab();
    const tab = await openTab();
    tab.sale('mine');
    older.getState().add(olderSale('3'));
    await told();
    expect(tab.sales().sort()).toEqual(['1', '2', '3', 'mine']);
    older.getState().retry('oq_1');
    older.getState().markSynced('oq_1');
    await told();
    expect(tab.sales().sort()).toEqual(['2', '3', 'mine']);
    older.getState().clear();
    await told();
    expect(tab.sales()).toEqual(['mine']);
    expect((await openTab()).sales()).toEqual(['mine']);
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
    older.getState().markSynced('oq_3');
    await told();
    expect(tab.sales()).not.toContain('3');
    expect(tab.sales()).toHaveLength(40);
    expect((await openTab()).sales()).toHaveLength(40);
  });
});
