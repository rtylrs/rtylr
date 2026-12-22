import { withPersistenceSuppressed } from '../../shared/services/storage/posTenantStorage';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { retrySessionClose, syncPendingSessionCloses } from './sessionCloseQueueSync';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

beforeEach(() => {
  clearTestBusinessToken();
  setTestBusinessToken(101);
  useSessionCloseQueueStore.setState({ queue: [], countNotices: [] });
});

afterEach(() => {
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

  it('keeps a blind replay for the original operator without amounts after rehydration', async () => {
    const entry = enqueue();
    vi.stubGlobal('fetch', async () => Response.json({ replayed: true }));
    expect(await retrySessionClose(entry.id)).toBe(true);
    expect(store.getState().queue).toEqual([]);
    withPersistenceSuppressed(() => store.setState({ countNotices: [] }));
    expect(store.getState().countNotices).toEqual([]);
    await store.persist.rehydrate();
    expect(store.getState().countNotices).toEqual([
      { id: expect.any(String), replayed: true, userId: '8', countedAt: entry.queuedAt },
    ]);
  });

  it.each([{}, { replayed: false }, { replayed: true, counts: [{ currency: 'USD', counted: 95 }] }])(
    'keeps first receipts and matching visible counts silent for %j', async (receipt) => {
      const entry = enqueue();
      vi.stubGlobal('fetch', async () => Response.json(receipt));
      expect(await retrySessionClose(entry.id)).toBe(true);
      expect(store.getState().countNotices).toEqual([]);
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
