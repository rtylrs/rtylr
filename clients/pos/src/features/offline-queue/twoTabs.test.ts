import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { droppedConnection, fakeTillClient, resetServer, server, TEST_SESSION_ID } from '../../test/fakeTillServer';
import { closeAllTabs, shareStorageBetweenTabs } from '../../test/__tests__/browserStorage';
import { installFakeLocks, removeFakeLocks } from '../../test/fakeLocks';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

/** One server for both tabs: each tab loads its modules again, and a mock with them. */
const shared = vi.hoisted(() => ({ client: {} as object }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => shared.client,
}));

vi.mock('../../shared/services/storage/tenantHydration', () => ({
  getHydratedBusinessId: () => '101',
  onHydratedBusinessChange: () => () => undefined,
}));

vi.mock('../register/receipt/receiptPhotoQueue', () => ({
  syncPendingReceiptPhotos: async () => ({ attached: 0, failed: 0 }),
  receiptEntryRecorded: async () => undefined,
  forgetUnrecordedReceiptPhotos: async () => undefined,
}));

const MINUTE = 60_000;
const LEASE = 'pos-sending:101';
const STORED = 'pos-offline-queue:101';

/** The till as one tab loads it, with its own copy of every queue. */
async function openTab() {
  vi.resetModules();
  const { useOfflineQueueStore } = await import('../../shared/stores/offlineQueueStore');
  const { useSessionCloseQueueStore } = await import('../../shared/stores/sessionCloseQueueStore');
  const { useOfflineQueue } = await import('./useOfflineQueue');
  const { signInForClose } = await import('../close-session/closeTestIdentity');
  const { retrySessionClose } = await import('../close-session/sessionCloseQueueSync');
  const { closeSessionWithFallback } = await import('../close-session/closeSessionWorkflow');
  const { sendOneClose } = await import('./sendQueues');
  const { useOfflineQueueAutoSync } = await import('./useOfflineQueueAutoSync');
  await useOfflineQueueStore.persist.rehydrate();
  await useSessionCloseQueueStore.persist.rehydrate();
  const till = renderHook(() => useOfflineQueue());
  return {
    sale: (notes: string) =>
      useOfflineQueueStore.getState().enqueue(
        { sessionId: String(TEST_SESSION_ID), locationId: '4', paymentMethod: 'cash', items: [], notes },
        { tender: { paymentMethod: 'cash', amountPaid: 30, localOrderId: notes } }
      ),
    sales: () => useOfflineQueueStore.getState().queue.map((q) => q.order.notes),
    queue: () => useOfflineQueueStore.getState().queue,
    markSynced: useOfflineQueueStore.getState().markSynced,
    closes: useSessionCloseQueueStore,
    signInForClose,
    retrySessionClose,
    closeSessionWithFallback,
    sendOneClose,
    till: () => till.result.current,
    startSending: () => renderHook(() => useOfflineQueueAutoSync()),
  };
}

const stored = (): { order: { notes: string } }[] =>
  JSON.parse(window.localStorage.getItem(STORED) ?? '{"state":{"queue":[]}}').state.queue;

async function pass(ms: number): Promise<void> {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  resetServer();
  shared.client = fakeTillClient();
  clearTestBusinessToken();
  setTestBusinessToken(101);
  shareStorageBetweenTabs();
});

afterEach(() => {
  cleanup();
  closeAllTabs();
  vi.restoreAllMocks();
  vi.useRealTimers();
  clearTestBusinessToken();
});

describe('two open tabs of one till', () => {
  it('keeps a sale taken in each of them', async () => {
    const a = await openTab();
    const b = await openTab();
    a.sale('from A');
    b.sale('from B');
    await pass(0);
    expect(stored().map((q) => q.order.notes)).toEqual(['from A', 'from B']);
    expect(a.sales()).toEqual(['from A', 'from B']);
    expect(b.sales()).toEqual(['from A', 'from B']);
  });

  it('keeps a sale whose write this browser refused, next to one from the other tab', async () => {
    const a = await openTab();
    const b = await openTab();
    clearTestBusinessToken();
    a.sale('not stored');
    setTestBusinessToken(101);
    b.sale('from B');
    await pass(0);
    expect(a.sales()).toEqual(['from B', 'not stored']);
    expect(stored()).toHaveLength(2);
  });

  it('loses no sale, and brings none back, when their writes cross', async () => {
    const a = await openTab();
    const gone = a.sale('gone');
    await openTab();
    const before = window.localStorage.getItem(STORED) ?? '';
    const b = await openTab();
    b.sale('new');
    a.markSynced(gone.id);
    // The list as a tab wrote it that had seen neither change.
    window.localStorage.setItem(STORED, before);
    await pass(0);
    const c = await openTab();
    expect(c.sales()).toEqual(['new']);
    expect(a.sales()).toEqual(['new']);
    expect(b.sales()).toEqual(['new']);
  });

  it('does not bring back what the other one cleared', async () => {
    const a = await openTab();
    a.sale('1');
    const b = await openTab();
    a.till().clear();
    b.sale('2');
    await pass(0);
    expect(b.sales()).toEqual(['2']);
    expect(stored()).toHaveLength(1);
  });

  it('keeps its sales when a sign-out elsewhere empties the storage, and stores them again', async () => {
    const a = await openTab();
    a.sale('1');
    a.sale('2');
    for (const key of Object.keys(window.localStorage).sort()) {
      window.localStorage.removeItem(key);
      await pass(0);
    }
    expect(a.sales().sort()).toEqual(['1', '2']);
    const b = await openTab();
    b.sale('3');
    a.sale('4');
    await pass(0);
    expect(a.sales().sort()).toEqual(['1', '2', '3', '4']);
    expect(b.sales().sort()).toEqual(['1', '2', '3', '4']);
    expect(stored()).toHaveLength(4);
  });

  it('dismisses a count notice in both', async () => {
    const a = await openTab();
    const b = await openTab();
    a.signInForClose(TEST_SESSION_ID);
    b.signInForClose(TEST_SESSION_ID);
    const entry = a.closes.getState().enqueue({ sessionId: TEST_SESSION_ID, closingFloat: 1, expected: 2, variance: -1 });
    server.closes.push({ id: String(TEST_SESSION_ID), closingFloat: 2 });
    server.open = false;
    expect(await a.retrySessionClose(entry.id)).toBe(true);
    await pass(0);
    expect(b.closes.getState().receipts).toMatchObject([{ id: entry.id, kind: 'difference' }]);
    b.closes.getState().dismissCountNotice(entry.id);
    await pass(0);
    expect(a.closes.getState().receipts).toEqual([]);
    const restarted = await openTab();
    expect(restarted.closes.getState().receipts).toEqual([]);
    expect(restarted.closes.getState().queue).toEqual([]);
  });

  describe.each([
    ['with the browser lock', installFakeLocks],
    ['in a browser without it', removeFakeLocks],
  ])('%s', (_name, setLocks) => {
    beforeEach(setLocks);

    it('reserves a suspended direct close across tabs and reload, then settles it once', async () => {
      const a = await openTab();
      a.signInForClose(TEST_SESSION_ID);
      let release!: () => void;
      const delayed = new Promise<void>((resolve) => { release = resolve; });
      const closeSession = vi.fn(async () => {
        await delayed;
        return { replayed: true };
      });
      const request = {
        payload: { closingFloat: 60, expected: 80, variance: -20 },
        resolveSessionId: async () => TEST_SESSION_ID,
        closeSession,
      };
      const sending = a.closeSessionWithFallback(request);
      await pass(1000);
      expect(closeSession).toHaveBeenCalledOnce();
      const b = await openTab();
      b.signInForClose(TEST_SESSION_ID);
      expect(b.closes.getState().queue).toMatchObject([{ status: 'syncing' }]);
      await expect(b.closeSessionWithFallback(request)).rejects.toThrow();
      const [entry] = b.closes.getState().queue;
      const retry = b.sendOneClose(entry.id);
      await pass(1000);
      expect(server.closes).toHaveLength(0);
      release();
      await pass(3000);
      await sending;
      expect(await retry).toEqual({ sent: true });
      expect(server.closes).toHaveLength(0);
      expect(closeSession).toHaveBeenCalledOnce();
      const restarted = await openTab();
      expect(restarted.closes.getState().queue).toEqual([]);
      expect(restarted.closes.getState().receipts).toMatchObject([{ id: entry.id, kind: 'replay' }]);
    });

    it('blocks manual retry before touching the original session money for a different operator', async () => {
      const a = await openTab();
      a.signInForClose(TEST_SESSION_ID);
      const entry = a.closes.getState().enqueue({ sessionId: TEST_SESSION_ID, closingFloat: 5, expected: 5, variance: 0 });
      a.sale('waiting');
      const b = await openTab();
      b.signInForClose(TEST_SESSION_ID, '9');
      expect(await b.sendOneClose(entry.id)).toEqual({ sent: false, left: 0 });
      expect(server.log).toEqual([]);
      expect(b.sales()).toEqual(['waiting']);
      expect(b.closes.getState().queue).toHaveLength(1);
    });

    it('recovers a stranded syncing attempt only for the original operator', async () => {
      const a = await openTab();
      a.signInForClose(TEST_SESSION_ID);
      const entry = a.closes.getState().enqueue({ sessionId: TEST_SESSION_ID, closingFloat: 5, expected: 5, variance: 0 });
      a.closes.getState().retry(entry.id);
      a.signInForClose(TEST_SESSION_ID, '9');
      expect(await a.sendOneClose(entry.id)).toEqual({ sent: false, left: 0 });
      expect(server.log).toEqual([]);
      a.signInForClose(TEST_SESSION_ID);
      const retry = a.sendOneClose(entry.id);
      await pass(2000);
      expect(await retry).toEqual({ sent: true });
      expect(server.closes).toHaveLength(1);
      expect(a.closes.getState().queue).toEqual([]);
    });

    it('sends every sale once when both wake up together', async () => {
      const a = await openTab();
      for (const notes of ['1', '2', '3']) a.sale(notes);
      const b = await openTab();
      a.startSending();
      b.startSending();
      await pass(10_000);
      expect(server.orders).toEqual(['1', '2', '3']);
      expect(server.paid).toEqual(['501', '502', '503']);
      expect(a.sales()).toEqual([]);
      expect(b.sales()).toEqual([]);
    });

    it('creates no second order when Retry is pressed in the other one during the send', async () => {
      const { createOrder } = fakeTillClient();
      let answer = (): void => undefined;
      vi.spyOn(fakeTillClient(), 'createOrder').mockImplementationOnce(async (request) => {
        const created = await createOrder(request);
        await new Promise<void>((resolve) => {
          answer = resolve;
        });
        return created;
      });
      const a = await openTab();
      const sale = a.sale('slow');
      const b = await openTab();
      a.startSending();
      await pass(1000);
      const press = b.till().retry(sale.id);
      await pass(1000);
      answer();
      await pass(5000);
      expect(await press).toBe(true);
      expect(server.orders).toEqual(['slow']);
      expect(server.paid).toEqual(['501']);
    });

    it('charges nothing for a late answer when the other one finished the sale', async () => {
      server.forgetsKeys = true;
      const { createOrder } = fakeTillClient();
      let answer = (): void => undefined;
      vi.spyOn(fakeTillClient(), 'createOrder').mockImplementationOnce(async (request) => {
        const created = await createOrder(request);
        await new Promise<void>((resolve) => {
          answer = resolve;
        });
        return created;
      });
      const a = await openTab();
      const sale = a.sale('late');
      const b = await openTab();
      a.startSending();
      await pass(MINUTE + 5000);
      expect(b.queue()).toMatchObject([{ status: 'failed', unanswered: true }]);
      void b.till().retry(sale.id);
      await pass(5000);
      expect(server.paid).toEqual(['502']);
      answer();
      await pass(1000);
      expect(server.paid).toEqual(['502']);
    });
  });
});

describe('the turn to send in a browser without a lock', () => {
  beforeEach(removeFakeLocks);

  it('is free again some minutes after a tab crashed while sending', async () => {
    window.localStorage.setItem(LEASE, JSON.stringify({ tab: 'gone', until: Date.now() + 3 * MINUTE }));
    const b = await openTab();
    b.sale('1');
    b.startSending();
    await pass(2 * MINUTE);
    expect(server.orders).toEqual([]);
    await pass(2 * MINUTE);
    expect(server.orders).toEqual(['1']);
  });

  it('is not taken back by a tab that slept through it, and that tab stops sending', async () => {
    const { createOrder } = fakeTillClient();
    let answer = (): void => undefined;
    vi.spyOn(fakeTillClient(), 'createOrder').mockImplementationOnce(async (request) => {
      const created = await createOrder(request);
      await new Promise<void>((resolve) => {
        answer = resolve;
      });
      return created;
    });
    const a = await openTab();
    for (const notes of ['1', '2', '3']) a.sale(notes);
    a.startSending();
    await pass(1000);
    const others = JSON.stringify({ tab: 'other', until: Date.now() + 3 * MINUTE });
    window.localStorage.setItem(LEASE, others);
    await pass(20_000);
    expect(window.localStorage.getItem(LEASE)).toBe(others);
    answer();
    await pass(5000);
    expect(server.orders).toEqual(['1']);
    expect(a.sales()).toEqual(['2', '3']);
    expect(window.localStorage.getItem(LEASE)).toBe(others);

    window.localStorage.removeItem(LEASE);
    await pass(MINUTE);
    expect(server.orders).toEqual(['1', '2', '3']);
  });

  it('is given back when the tab is closed', async () => {
    vi.spyOn(fakeTillClient(), 'createOrder').mockImplementation(() => new Promise(() => undefined));
    const a = await openTab();
    a.sale('1');
    a.startSending();
    await pass(1000);
    expect(window.localStorage.getItem(LEASE)).not.toBeNull();
    window.dispatchEvent(new Event('pagehide'));
    expect(window.localStorage.getItem(LEASE)).toBeNull();
  });

  it('is given back when the tab is closed right after it took it', async () => {
    const a = await openTab();
    a.sale('1');
    a.startSending();
    await pass(100);
    expect(window.localStorage.getItem(LEASE)).not.toBeNull();
    expect(server.orders).toEqual([]);
    window.dispatchEvent(new Event('pagehide'));
    expect(window.localStorage.getItem(LEASE)).toBeNull();
  });

  it('is kept through a send of a minute, and given back after it', async () => {
    server.before = (call) => {
      if (call === 'order') throw droppedConnection();
    };
    const a = await openTab();
    a.sale('1');
    a.startSending();
    await pass(5000);
    expect(window.localStorage.getItem(LEASE)).toBeNull();
  });
});
