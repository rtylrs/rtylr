import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  apiError,
  droppedConnection,
  fakeTillClient,
  resetServer,
  server,
  TEST_SESSION_ID,
} from '../../test/fakeTillServer';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { useCashMovementQueueStore, type CashMovementPayload } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useOfflineQueue } from './useOfflineQueue';
import { useOfflineQueueAutoSync } from './useOfflineQueueAutoSync';

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (await import('../../test/fakeTillServer')).fakeTillClient,
}));

vi.mock('../../shared/services/storage/tenantHydration', () => ({
  getHydratedBusinessId: () => '101',
  onHydratedBusinessChange: () => () => undefined,
}));

vi.mock('../register/receipt/receiptPhotoQueue', () => ({
  syncPendingReceiptPhotos: async () => {
    server.log.push('photos');
    return { attached: 0, failed: 0 };
  },
  receiptEntryRecorded: async () => undefined,
  forgetUnrecordedReceiptPhotos: async () => undefined,
}));

const cash = useCashMovementQueueStore;
const closes = useSessionCloseQueueStore;
const orders = useOfflineQueueStore;

const MINUTE = 60_000;

function queueEntry(id: string | null, payload: Partial<CashMovementPayload> = {}) {
  return cash.getState().enqueue({
    action: 'paid_out',
    payload: {
      branch_id: 4,
      session_id: TEST_SESSION_ID,
      employee_id: 7,
      amount: 50,
      ...(id ? { client_entry_id: id } : {}),
      ...payload,
    },
  });
}

const queueClose = (counts?: { currency: string; counted: number }[]) =>
  closes.getState().enqueue({
    sessionId: TEST_SESSION_ID,
    closingFloat: 150,
    expected: 150,
    variance: 0,
    ...(counts ? { counts } : {}),
  });

const queueOrder = () =>
  orders.getState().enqueue(
    { sessionId: String(TEST_SESSION_ID), locationId: '4', paymentMethod: 'cash', items: [] },
    { tender: { paymentMethod: 'cash', amountPaid: 30, localOrderId: 'local-1' } }
  );

/** Mounts the automatic sync and lets everything it can send now finish. */
async function startAutoSync(): Promise<void> {
  renderHook(() => useOfflineQueueAutoSync());
  await pass(0);
}

async function pass(ms: number): Promise<void> {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function syncAll(): Promise<void> {
  const { result } = renderHook(() => useOfflineQueue());
  await act(async () => {
    await result.current.flush();
  });
}

const sent = (kind: string): string[] => server.log.filter((line) => line.startsWith(kind));

beforeEach(() => {
  vi.useFakeTimers();
  resetServer();
  clearTestBusinessToken();
  setTestBusinessToken(101);
  cash.setState({ queue: [] });
  closes.setState({ queue: [] });
  orders.setState({ queue: [], online: true });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  clearTestBusinessToken();
});

describe.each([
  ['automatic sync', startAutoSync],
  ['Sync all', syncAll],
])('the order of sending: %s', (_name, send) => {
  it('sends sales, then cash entries, then photos, then the close', async () => {
    queueClose();
    queueEntry('entry-1');
    queueOrder();

    await send();

    expect(server.log).toEqual(['order', 'charge', 'entry:entry-1', 'photos', 'close:10']);
    expect(server.entries).toHaveLength(1);
    expect(server.open).toBe(false);
    expect(cash.getState().queue).toEqual([]);
    expect(closes.getState().queue).toEqual([]);
  });

  it('sends the older entry first', async () => {
    queueEntry('older');
    await pass(1000);
    queueEntry('newer');

    await send();

    expect(sent('entry')).toEqual(['entry:older', 'entry:newer']);
  });

  it('lets a close count a currency that only a waiting entry brought in', async () => {
    queueEntry('lira', { currency: 'LBP', amount: 895000 });
    queueClose([{ currency: 'LBP', counted: 895000 }]);

    await send();

    expect(server.entries).toHaveLength(1);
    expect(server.closes).toHaveLength(1);
  });

  it('never sends another business its entries', async () => {
    cash.getState().enqueue({
      action: 'drop',
      payload: { branch_id: 9, session_id: 77, employee_id: 1, amount: 5, client_entry_id: 'other-business' },
      businessId: '202',
    });
    queueEntry('ours');

    await send();

    expect(sent('entry')).toEqual(['entry:ours']);
    expect(cash.getState().queue).toMatchObject([{ businessId: '202', status: 'pending' }]);
  });
});

describe('trying again', () => {
  it('keeps an entry whose connection dropped and sends it later with no network event', async () => {
    let dropped = false;
    server.before = (call) => {
      if (call !== 'entry' || dropped) return;
      dropped = true;
      throw droppedConnection();
    };
    queueEntry('entry-1');

    await startAutoSync();
    expect(cash.getState().queue).toMatchObject([{ status: 'pending', lastError: 'Failed to fetch' }]);

    await pass(MINUTE);
    expect(server.entries).toHaveLength(1);
    expect(cash.getState().queue).toEqual([]);
  });

  it('sends an entry queued while the till still looks online', async () => {
    await startAutoSync();
    queueEntry('entry-1');
    await pass(MINUTE);
    expect(server.entries).toHaveLength(1);
  });

  it('waits longer after each failed try, and stops once nothing waits', async () => {
    let down = true;
    server.before = () => {
      if (down) throw droppedConnection();
    };
    queueEntry('entry-1');
    await startAutoSync();

    const perWindow: number[] = [];
    for (let i = 0; i < 4; i += 1) {
      const before = sent('entry').length;
      await pass(2 * MINUTE);
      perWindow.push(sent('entry').length - before);
    }
    expect(perWindow[0]).toBeGreaterThan(perWindow[3]);

    down = false;
    await pass(10 * MINUTE);
    expect(cash.getState().queue).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('does not send while the till is offline', async () => {
    orders.setState({ online: false });
    queueEntry('entry-1');
    await startAutoSync();
    await pass(10 * MINUTE);
    expect(server.log).toEqual([]);
  });

  it('marks an entry the server refuses as failed at once', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(403, 'Not allowed at this location');
    };
    queueEntry('entry-1');
    await startAutoSync();
    await pass(10 * MINUTE);
    expect(sent('entry')).toHaveLength(1);
    expect(cash.getState().queue).toMatchObject([{ status: 'failed', lastError: 'Not allowed at this location' }]);
  });

  it('never sends an entry without an id twice, because the server would record it twice', async () => {
    server.before = () => {
      throw droppedConnection();
    };
    queueEntry(null, { amount: 5 });
    await startAutoSync();
    expect(cash.getState().queue).toMatchObject([{ status: 'failed' }]);
  });

  it('charges an order again only when the server already gave it an id', async () => {
    let charges = 0;
    server.before = (call) => {
      if (call !== 'charge') return;
      charges += 1;
      if (charges === 1) throw droppedConnection();
    };
    queueOrder();

    await startAutoSync();
    expect(orders.getState().queue).toMatchObject([{ status: 'pending', serverOrderId: '501' }]);
    await pass(MINUTE);

    expect(sent('order')).toHaveLength(1);
    expect(sent('charge')).toHaveLength(2);
    expect(orders.getState().queue).toEqual([]);
  });

  it('leaves an order the server may have created to the cashier', async () => {
    server.before = (call) => {
      if (call === 'order') throw droppedConnection();
    };
    queueOrder();
    await startAutoSync();
    await pass(10 * MINUTE);
    expect(sent('order')).toHaveLength(1);
    expect(orders.getState().queue).toMatchObject([{ status: 'failed' }]);
  });
});

describe('a close waits for its session', () => {
  it('holds the close while an entry of the same session waits', async () => {
    let down = true;
    server.before = (call) => {
      if (call === 'entry' && down) throw droppedConnection();
    };
    queueEntry('entry-1');
    queueClose();

    await startAutoSync();
    expect(sent('close')).toEqual([]);

    down = false;
    await pass(5 * MINUTE);
    expect(server.entries).toHaveLength(1);
    expect(server.closes).toHaveLength(1);
  });

  it('gives up on an entry that always gets a 500, and then closes', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(500, 'Internal error');
    };
    queueEntry('bad');
    queueClose();

    await startAutoSync();
    expect(server.closes).toHaveLength(0);
    await pass(30 * MINUTE);

    expect(sent('entry')).toHaveLength(5);
    expect(cash.getState().queue).toMatchObject([{ status: 'failed', lastError: 'Internal error' }]);
    expect(server.closes).toHaveLength(1);
  });

  it('never gives up on an entry because nothing answers', async () => {
    let down = true;
    server.before = () => {
      if (down) throw droppedConnection();
    };
    queueEntry('entry-1');
    queueClose();

    await startAutoSync();
    await pass(120 * MINUTE);
    expect(cash.getState().queue).toMatchObject([{ status: 'pending' }]);

    down = false;
    await pass(5 * MINUTE);
    expect(server.entries).toHaveLength(1);
    expect(server.closes).toHaveLength(1);
  });

  it('counts an entry the server never answers, so it cannot hold the close for ever', async () => {
    vi.spyOn(fakeTillClient(), 'createRegisterEntry').mockImplementation(() => new Promise(() => undefined));
    queueEntry('stuck');
    queueClose();
    await startAutoSync();
    await pass(60 * MINUTE);
    vi.restoreAllMocks();
    expect(cash.getState().queue).toMatchObject([{ status: 'failed' }]);
    expect(server.closes).toHaveLength(1);
  });

  it('does not hold the close of another session', async () => {
    server.before = (call) => {
      if (call === 'entry') throw droppedConnection();
    };
    queueEntry('other-session', { session_id: 99 });
    queueClose();
    await startAutoSync();
    expect(server.closes).toHaveLength(1);
  });

  it('retries a single close only after its entries are in', async () => {
    const close = queueClose();
    closes.getState().markFailed(close.id, 'old failure');
    queueEntry('entry-1');
    const { result } = renderHook(() => useOfflineQueue());

    await act(async () => {
      await result.current.retrySessionClose(close.id);
    });

    expect(sent('entry').concat(sent('close'))).toEqual(['entry:entry-1', 'close:10']);
    expect(server.entries).toHaveLength(1);
    expect(server.closes).toHaveLength(1);
  });

  it('does not send a single close while an entry still cannot go', async () => {
    const close = queueClose();
    queueEntry('entry-1');
    server.before = (call) => {
      if (call === 'entry') throw droppedConnection();
    };
    const { result } = renderHook(() => useOfflineQueue());

    await act(async () => {
      await result.current.retrySessionClose(close.id);
    });

    expect(sent('close')).toEqual([]);
    expect(closes.getState().queue).toHaveLength(1);
  });
});

describe('what failed before is never sent by itself', () => {
  it.each([
    ['automatic sync', startAutoSync],
    ['Sync all', syncAll],
  ])('leaves failed entries and failed closes alone: %s', async (_name, send) => {
    const entry = queueEntry('typed-again');
    cash.getState().markFailed(entry.id, 'Failed to fetch');
    const close = queueClose();
    closes.getState().markFailed(close.id, 'Failed to fetch');

    await send();
    await pass(30 * MINUTE);

    expect(server.log.filter((line) => line !== 'photos')).toEqual([]);
    expect(cash.getState().queue).toHaveLength(1);
    expect(closes.getState().queue).toHaveLength(1);
  });
});

describe('one send at a time', () => {
  it('does not send an order twice when a timer fires during a manual Retry', async () => {
    let answer = (): void => undefined;
    const order = queueOrder();
    orders.getState().markFailed(order.id, 'old failure');
    const { result } = renderHook(() => useOfflineQueue());
    const { createOrder } = fakeTillClient();
    const slow = vi.spyOn(fakeTillClient(), 'createOrder').mockImplementationOnce(async () => {
      await new Promise<void>((resolve) => {
        answer = resolve;
      });
      return createOrder();
    });

    let retried: Promise<boolean> = Promise.resolve(false);
    act(() => {
      retried = result.current.retry(order.id);
    });
    await startAutoSync();
    await pass(MINUTE / 2);
    answer();
    await act(async () => {
      await retried;
    });
    await pass(5 * MINUTE);

    expect(slow).toHaveBeenCalledTimes(1);
    expect(sent('charge')).toHaveLength(1);
    expect(orders.getState().queue).toEqual([]);
  });
});
