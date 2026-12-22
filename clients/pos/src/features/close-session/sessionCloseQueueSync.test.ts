import { storedRows } from '../../shared/services/storage/storedRows';
import { SEND_LIMIT_MS } from '../offline-queue/sendLimit';
import { posBusinessStorage, withPersistenceSuppressed } from '../../shared/services/storage/posTenantStorage';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { retrySessionClose, syncPendingSessionCloses } from './sessionCloseQueueSync';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

beforeEach(() => {
  clearTestBusinessToken();
  setTestBusinessToken(101);
  useSessionCloseQueueStore.setState({ queue: [], countNotices: [], replayNotices: [] });
});

afterEach(() => {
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

  it('lets an older tab render differences and rewrite its lists without losing a blind replay', async () => {
    const entry = enqueue();
    store.getState().addCountNotice([{ currency: 'KWD', sent: 3.075, recorded: null }]);
    vi.stubGlobal('fetch', async () => Response.json({ replayed: true }));
    expect(await retrySessionClose(entry.id)).toBe(true);

    const older = storedRows(posBusinessStorage, 'pos-session-close-queue', ['queue', 'countNotices']);
    const snapshot = older.read();
    const rendered = [...snapshot.rows.values()].flatMap((text) => {
      const notice: { differences: { sent: number }[] } = JSON.parse(text);
      return notice.differences.map(({ sent }) => sent);
    });
    expect(rendered).toEqual([3.075]);
    older.write(snapshot, snapshot.rows);
    withPersistenceSuppressed(() => store.setState({ countNotices: [], replayNotices: [] }));
    await store.persist.rehydrate();
    expect(store.getState().countNotices).toHaveLength(1);
    expect(store.getState().replayNotices).toMatchObject([{ id: entry.id, userId: '8' }]);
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
    const receipt = blind ? { replayed: true } : { replayed: true, counts: [{ currency: 'USD', counted: 90 }] };
    const fetch = vi.fn()
      .mockImplementationOnce(async () => {
        await delayed;
        return Response.json(receipt);
      })
      .mockResolvedValueOnce(Response.json({ sessions: [] }))
      .mockResolvedValueOnce(Response.json(receipt));
    vi.stubGlobal('fetch', fetch);

    const first = retrySessionClose(entry.id);
    await vi.advanceTimersByTimeAsync(SEND_LIMIT_MS);
    expect(await first).toBe(false);
    expect(await retrySessionClose(entry.id)).toBe(true);
    const notices = () => [...store.getState().countNotices, ...store.getState().replayNotices];
    expect(notices()).toMatchObject([{ id: entry.id }]);
    if (dismissed) store.getState().dismissCountNotice(entry.id);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(notices()).toHaveLength(dismissed ? 0 : 1);
    await store.persist.rehydrate();
    expect(notices()).toHaveLength(dismissed ? 0 : 1);
  });

  it('keeps one receipt when the same queued close is recorded again from stale state', () => {
    const entry = enqueue();
    const by = { userId: entry.userId, countedAt: entry.queuedAt };
    store.getState().addReplayNotice(by, entry.id);
    withPersistenceSuppressed(() => store.setState({ replayNotices: [] }));
    store.getState().addReplayNotice(by, entry.id);
    expect(store.getState().replayNotices).toMatchObject([{ id: entry.id }]);
  });

  it('keeps a blind replay for the original operator without amounts after rehydration', async () => {
    const entry = enqueue();
    vi.stubGlobal('fetch', async () => Response.json({ replayed: true }));
    expect(await retrySessionClose(entry.id)).toBe(true);
    expect(store.getState().queue).toEqual([]);
    withPersistenceSuppressed(() => store.setState({ replayNotices: [] }));
    expect(store.getState().replayNotices).toEqual([]);
    await store.persist.rehydrate();
    expect(store.getState().countNotices).toEqual([]);
    expect(store.getState().replayNotices).toEqual([
      { id: entry.id, replayed: true, userId: '8', countedAt: entry.queuedAt },
    ]);
  });

  it.each([{}, { replayed: false }, { replayed: true, counts: [{ currency: 'USD', counted: 95 }] }])(
    'keeps first receipts and matching visible counts silent for %j', async (receipt) => {
      const entry = enqueue();
      vi.stubGlobal('fetch', async () => Response.json(receipt));
      expect(await retrySessionClose(entry.id)).toBe(true);
      expect(store.getState().countNotices).toEqual([]);
      expect(store.getState().replayNotices).toEqual([]);
    }
  );

  it('preserves visible differences on replay', async () => {
    const entry = enqueue();
    vi.stubGlobal('fetch', async () => Response.json({
      replayed: true, counts: [{ currency: 'USD', counted: 90 }],
    }));
    expect(await retrySessionClose(entry.id)).toBe(true);
    expect(store.getState().countNotices).toMatchObject([
      { userId: '8', differences: [{ currency: 'USD', sent: 95, recorded: 90 }] },
    ]);
  });
});
