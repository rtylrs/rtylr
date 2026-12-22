import { hasUnresolvedClose } from './closeSessionWorkflow';
import { signInForClose } from './closeTestIdentity';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { storedRows } from '../../shared/services/storage/storedRows';
import { SEND_LIMIT_MS } from '../offline-queue/sendLimit';
import { posBusinessStorage, withPersistenceSuppressed } from '../../shared/services/storage/posTenantStorage';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { retrySessionClose, syncPendingSessionCloses } from './sessionCloseQueueSync';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

beforeEach(() => {
  clearTestBusinessToken();
  signInForClose(42);
  useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  clearTestBusinessToken();
});

describe('syncPendingSessionCloses', () => {
  it('syncs only pending queued session closes from the store', async () => {
    const first = useSessionCloseQueueStore.getState().enqueue({
      sessionId: 42,
      closingFloat: 95,
      expected: 100,
      variance: -5,
    });
    const failed = useSessionCloseQueueStore.getState().enqueue({
      sessionId: 87,
      closingFloat: 200,
      expected: 200,
      variance: 0,
    });
    useSessionCloseQueueStore.getState().markFailed(failed.id, 'previous failure');

    const syncClose = vi.fn(async () => undefined);

    const result = await syncPendingSessionCloses(syncClose);

    expect(result).toEqual({ attempted: 1, synced: 1, failed: 0 });
    expect(syncClose).toHaveBeenCalledOnce();
    expect(syncClose).toHaveBeenCalledWith(first.payload, '101', expect.objectContaining({ id: first.id }));
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
    expect(useSessionCloseQueueStore.getState().queue[0].id).toBe(failed.id);
  });
});

describe('retrySessionClose', () => {
  it('retries a single queued session close by id', async () => {
    const failed = useSessionCloseQueueStore.getState().enqueue({
      sessionId: 42,
      closingFloat: 95,
      expected: 100,
      variance: -5,
    });
    useSessionCloseQueueStore.getState().markFailed(failed.id, 'previous failure');
    const other = useSessionCloseQueueStore.getState().enqueue({
      sessionId: 87,
      closingFloat: 200,
      expected: 200,
      variance: 0,
    });

    const syncClose = vi.fn(async () => undefined);

    const result = await retrySessionClose(failed.id, syncClose);

    expect(result).toBe(true);
    expect(syncClose).toHaveBeenCalledWith(failed.payload, '101', expect.objectContaining({ id: failed.id }));
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
    expect(useSessionCloseQueueStore.getState().queue[0].id).toBe(other.id);
  });

  it('returns false for an unknown session close queue id', async () => {
    const syncClose = vi.fn(async () => undefined);

    await expect(retrySessionClose('missing', syncClose)).resolves.toBe(false);

    expect(syncClose).not.toHaveBeenCalled();
  });
});

describe('receipts for queued closes', () => {
  const store = useSessionCloseQueueStore;
  const enqueue = () => store.getState().enqueue(
    { sessionId: 42, closingFloat: 95, expected: 100, variance: -5 },
    { userId: '8' }
  );

  const current = () => Response.json({
    has_open_session: true, session: { id: '42', location_id: '4' },
  });
  const replay = { message: 'Session closed successfully', replayed: true };
  const reply = (body: object) => async (url: RequestInfo | URL) =>
    String(url).endsWith('/current') ? current() : Response.json(body);

  const switches = {
    account: () => setTestBusinessToken(101, 99),
    business: () => setTestBusinessToken(202),
    operator: () => signInForClose(42, '9'),
    terminal: () => useTerminalContextStore.getState().setTerminalContext(4, 99),
    location: () => useTerminalContextStore.getState().setTerminalContext(5, 2),
    logout: () => useEmployeeSessionStore.getState().endSession(),
    expired: () => {
      const { employee } = useEmployeeSessionStore.getState();
      if (employee) useEmployeeSessionStore.setState({ employee: { ...employee, operatorTokenExpiresAt: new Date(0).toISOString() } });
    },
  };

  it.each(Object.entries(switches))('requires the original %s before sending and on return', async (_, change) => {
    const entry = enqueue();
    const fetch = vi.fn(async (url: RequestInfo | URL) => {
      if (String(url).endsWith('/current')) return current();
      change();
      return Response.json(replay);
    });
    vi.stubGlobal('fetch', fetch);
    change();
    expect(await retrySessionClose(entry.id)).toBe(false);
    expect(fetch).not.toHaveBeenCalled();
    signInForClose(42);
    expect(await retrySessionClose(entry.id)).toBe(false);
    expect(fetch).toHaveBeenCalledTimes(2);
    signInForClose(42);
    expect(store.getState().latest()).toMatchObject([{ id: entry.id }]);
    expect(store.getState().receipts).toEqual([]);
  });

  it.each(['removed', 'replaced'])('ignores a reply when the close was %s', async (change) => {
    const entry = enqueue();
    vi.stubGlobal('fetch', async (url: RequestInfo | URL) => {
      if (String(url).endsWith('/current')) return current();
      const replacement = { ...entry, payload: { ...entry.payload, closingFloat: 33 } };
      store.setState({ queue: change === 'removed' ? [] : [replacement] });
      return Response.json(replay);
    });
    expect(await retrySessionClose(entry.id)).toBe(false);
    await store.persist.rehydrate();
    expect(store.getState().receipts).toEqual([]);
    expect(store.getState().queue.map((row) => row.payload.closingFloat)).toEqual(change === 'removed' ? [] : [33]);
  });

  it('retains the original if storage refuses the receipt and retries the exact session after restart', async () => {
    const entry = enqueue();
    const write = localStorage.setItem.bind(localStorage);
    const refused = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
      if (value.includes('"kind":"replay"')) throw new DOMException('Storage full', 'QuotaExceededError');
      write(key, value);
    });
    vi.stubGlobal('fetch', reply(replay));
    expect(await retrySessionClose(entry.id)).toBe(false);
    refused.mockRestore();
    withPersistenceSuppressed(() => store.setState({ queue: [], receipts: [] }));
    useRegisterSessionStore.getState().setStatus('none');
    await store.persist.rehydrate();
    expect(store.getState().queue).toMatchObject([{ id: entry.id, payload: entry.payload }]);
    expect(await retrySessionClose(entry.id)).toBe(true);
    expect(store.getState().queue).toEqual([]);
    expect(store.getState().receipts).toMatchObject([{ id: entry.id, kind: 'replay' }]);
  });

  it('survives interruption between the verified receipt and refreshing the list', async () => {
    const entry = enqueue();
    const key = 'pos-scoped-session-closes:101';
    const before = localStorage.getItem(key);
    if (!before) throw new Error('Missing close list');
    vi.stubGlobal('fetch', reply(replay));
    expect(await retrySessionClose(entry.id)).toBe(true);
    localStorage.setItem(key, before);
    withPersistenceSuppressed(() => store.setState({ queue: [], receipts: [] }));
    await store.persist.rehydrate();
    expect(store.getState().queue).toEqual([]);
    expect(store.getState().receipts).toMatchObject([{ id: entry.id, kind: 'replay' }]);
  });

  it('leaves legacy closes for recovery without borrowing a current operator', async () => {
    const key = 'pos-session-close-queue:101';
    const old = { id: 'older', payload: { sessionId: 42, closingFloat: 88 }, queuedAt: new Date().toISOString() };
    const raw = JSON.stringify({ state: { queue: [old, { id: 'bad' }] } });
    localStorage.setItem(key, raw);
    const fetch = vi.fn();
    vi.stubGlobal('fetch', fetch);
    await store.persist.rehydrate();
    expect(store.getState().queue).toMatchObject([{ id: 'older', status: 'failed', legacy: true }]);
    expect(hasUnresolvedClose(42)).toBe(true);
    expect(hasUnresolvedClose(null)).toBe(false);
    expect(hasUnresolvedClose(43)).toBe(false);
    expect(await retrySessionClose(old.id)).toBe(false);
    expect(fetch).not.toHaveBeenCalled();
    expect(localStorage.getItem(key)).toBe(raw);
    localStorage.removeItem(key);
    await store.persist.rehydrate();
    expect(store.getState().queue).toEqual([]);
  });

  it('lets an older tab render differences and rewrite its lists without losing a blind replay', async () => {
    const entry = enqueue();
    const older = storedRows(posBusinessStorage, 'pos-session-close-queue', ['queue', 'countNotices']);
    expect(older.read().rows.size).toBe(0);
    const old = { id: 'prior', differences: [{ currency: 'KWD', sent: 3.075, recorded: null }] };
    older.write(older.read(), new Map([['countNotices:prior', JSON.stringify(old)]]));
    vi.stubGlobal('fetch', reply(replay));
    expect(await retrySessionClose(entry.id)).toBe(true);

    const snapshot = older.read();
    const rendered = [...snapshot.rows.values()].flatMap((text) => {
      const notice: { differences: { sent: number }[] } = JSON.parse(text);
      return notice.differences.map(({ sent }) => sent);
    });
    expect(rendered).toEqual([3.075]);
    older.write(snapshot, snapshot.rows);
    withPersistenceSuppressed(() => store.setState({ receipts: [] }));
    await store.persist.rehydrate();
    expect(store.getState().receipts).toMatchObject([{ id: entry.id, scope: { userId: '8' } }]);
  });

  it.each(['pending', 'failed', 'retrying'])('keeps an authorized late reply while %s', async (outcome) => {
    vi.useFakeTimers();
    const entry = enqueue();
    let release!: () => void;
    const delayed = new Promise<void>((resolve) => { release = resolve; });
    let rejectRetry!: () => void;
    const second = new Promise<void>((resolve) => { rejectRetry = resolve; });
    const fetch = vi.fn()
      .mockResolvedValueOnce(current())
      .mockImplementationOnce(async () => {
        await delayed;
        return Response.json(replay);
      })
      .mockResolvedValueOnce(Response.json({ sessions: [] }))
      .mockResolvedValueOnce(current())
      .mockImplementationOnce(async () => {
        if (outcome === 'retrying') await second;
        return Response.json({ error: 'Denied' }, { status: 403 });
      });
    vi.stubGlobal('fetch', fetch);
    const first = retrySessionClose(entry.id);
    await vi.advanceTimersByTimeAsync(SEND_LIMIT_MS);
    expect(await first).toBe(false);
    const retry = outcome === 'pending' ? null : retrySessionClose(entry.id);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().queue[0]?.status).toBe(outcome === 'retrying' ? 'syncing' : outcome);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().receipts).toMatchObject([{ id: entry.id, scope: { userId: '8' } }]);
    rejectRetry();
    await retry;
    await store.persist.rehydrate();
    expect(store.getState().queue).toEqual([]);
    expect(store.getState().receipts).toHaveLength(1);
  });

  it.each([
    { blind: true, dismissed: false },
    { blind: true, dismissed: true },
    { blind: false, dismissed: false },
    { blind: false, dismissed: true },
  ])('ignores a late receipt after a successful retry %j', async ({ blind, dismissed }) => {
    vi.useFakeTimers();
    const entry = enqueue();
    let release!: () => void;
    const delayed = new Promise<void>((resolve) => {
      release = resolve;
    });
    const receipt = blind ? replay : { ...replay, counts: [{ currency: 'USD', counted: 90, difference: -10 }] };
    const fetch = vi.fn()
      .mockResolvedValueOnce(current())
      .mockImplementationOnce(async () => {
        await delayed;
        return Response.json(receipt);
      })
      .mockResolvedValueOnce(Response.json({ sessions: [] }))
      .mockResolvedValueOnce(current())
      .mockResolvedValueOnce(Response.json(receipt));
    vi.stubGlobal('fetch', fetch);

    const first = retrySessionClose(entry.id);
    await vi.advanceTimersByTimeAsync(SEND_LIMIT_MS);
    expect(await first).toBe(false);
    expect(await retrySessionClose(entry.id)).toBe(true);
    const notices = () => store.getState().receipts;
    expect(notices()).toMatchObject([{ id: entry.id }]);
    if (dismissed) store.getState().dismissCountNotice(entry.id);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(notices()).toHaveLength(dismissed ? 0 : 1);
    await store.persist.rehydrate();
    expect(notices()).toHaveLength(dismissed ? 0 : 1);
  });

  it('keeps a blind replay for the original operator without amounts after rehydration', async () => {
    const entry = enqueue();
    vi.stubGlobal('fetch', reply(replay));
    expect(await retrySessionClose(entry.id)).toBe(true);
    expect(store.getState().queue).toEqual([]);
    withPersistenceSuppressed(() => store.setState({ receipts: [] }));
    expect(store.getState().receipts).toEqual([]);
    await store.persist.rehydrate();
    expect(store.getState().receipts).toEqual([
      { id: entry.id, kind: 'replay', scope: entry.scope, countedAt: entry.queuedAt, retries: 1 },
    ]);
  });

  it.each([{ ...replay, replayed: false }, { ...replay, counts: [{ currency: 'USD', counted: 95, difference: -5 }] }])(
    'keeps first receipts and matching visible counts silent for %j', async (receipt) => {
      const entry = enqueue();
      vi.stubGlobal('fetch', reply(receipt));
      expect(await retrySessionClose(entry.id)).toBe(true);
      expect(store.getState().receipts).toEqual([]);
    }
  );

  it('keeps only a neutral receipt for a discrepancy', async () => {
    const entry = enqueue();
    vi.stubGlobal('fetch', reply({
      ...replay, counts: [{ currency: 'USD', counted: 90, difference: -10 }],
    }));
    expect(await retrySessionClose(entry.id)).toBe(true);
    expect(store.getState().receipts).toEqual([
      { id: entry.id, kind: 'difference', scope: entry.scope, countedAt: entry.queuedAt, retries: 1 },
    ]);
  });
});
