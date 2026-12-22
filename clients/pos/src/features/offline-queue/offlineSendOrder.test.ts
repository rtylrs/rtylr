import { signInForClose } from '../close-session/closeTestIdentity';
import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  apiError,
  droppedConnection,
  fakeTillClient,
  keyConflict,
  resetServer,
  server,
  STILL_PROCESSING,
  TEST_SESSION_ID,
} from '../../test/fakeTillServer';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { useCashMovementQueueStore, type CashMovementPayload } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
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
      ...(id ? { client_entry_id: `queued-${id}` } : {}),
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

const queueOrder = (notes = '') =>
  orders.getState().enqueue(
    { sessionId: String(TEST_SESSION_ID), locationId: '4', paymentMethod: 'cash', items: [], notes },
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
  signInForClose(TEST_SESSION_ID, '7');
  cash.setState({ queue: [] });
  closes.setState({ queue: [], receipts: [] });
  orders.setState({ queue: [], online: true });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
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

    const onPinSignIn = send === startAutoSync ? ['photos'] : [];
    expect(server.log).toEqual([...onPinSignIn, 'order', 'charge', 'entry:queued-entry-1', 'photos', 'close:10']);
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

    expect(sent('entry')).toEqual(['entry:queued-older', 'entry:queued-newer']);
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

    expect(sent('entry')).toEqual(['entry:queued-ours']);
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
    let contacts = 0;
    server.before = () => {
      if (!down) return;
      contacts += 1;
      throw droppedConnection();
    };
    queueEntry('entry-1');
    await startAutoSync();

    const perWindow: number[] = [];
    for (let i = 0; i < 4; i += 1) {
      const before = contacts;
      await pass(2 * MINUTE);
      perWindow.push(contacts - before);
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

  it('holds an entry without an id even when the first response was lost', async () => {
    const cashPickup = vi.fn().mockRejectedValue(droppedConnection());
    Object.assign(fakeTillClient(), { cashPickup });
    queueEntry(null, { amount: 5 });
    await startAutoSync();
    await pass(10 * MINUTE);
    expect(cashPickup).not.toHaveBeenCalled();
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
    await pass(40 * MINUTE);

    const tries = sent('entry').length;
    await pass(60 * MINUTE);
    expect(sent('entry')).toHaveLength(tries);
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

    expect(sent('entry').concat(sent('close'))).toEqual(['entry:queued-entry-1', 'close:10']);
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
      return createOrder({});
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

describe('sales and a close when the server cannot be reached', () => {
  let down = true;
  const threeSales = () => ['first', 'second', 'third'].map((notes) => queueOrder(notes));
  const statuses = () => orders.getState().queue.map((order) => order.status);
  const pressClose = async (id: string) => {
    const { result } = renderHook(() => useOfflineQueue());
    let answer: Awaited<ReturnType<typeof result.current.retrySessionClose>> | undefined;
    await act(async () => {
      answer = await result.current.retrySessionClose(id);
    });
    return answer;
  };
  const retrySale = async (id: string) => {
    const { result } = renderHook(() => useOfflineQueue());
    await act(async () => {
      await result.current.retry(id);
    });
  };
  /** The connection goes while the first sale is being sent, and stays down. */
  const dropDuringFirstSale = () => {
    down = false;
    server.before = (call) => {
      if (call === 'order' && server.orders.length === 0) down = true;
      if (down) throw droppedConnection();
    };
  };
  const comeBack = () => {
    down = false;
    server.before = () => undefined;
  };

  beforeEach(() => {
    down = true;
    server.before = () => {
      if (down) throw droppedConnection();
    };
  });

  it.each([
    ['automatic sync', startAutoSync, () => pass(5 * MINUTE)],
    ['Sync all', syncAll, syncAll],
  ])('sends every sale before the close once it is back: %s', async (_name, send, sendAgain) => {
    threeSales();
    queueClose();

    await send();
    await pass(60 * MINUTE);
    expect(sent('order')).toEqual([]);
    expect(statuses()).toEqual(['pending', 'pending', 'pending']);

    comeBack();
    await sendAgain();
    expect(server.orders).toEqual(['first', 'second', 'third']);
    expect(server.paid).toEqual(['501', '502', '503']);
    expect(server.log.filter((line) => line !== 'photos').slice(-1)).toEqual(['close:10']);
    expect(server.closes).toHaveLength(1);
  });

  it("sends every sale before the close once it is back: the close's own button", async () => {
    threeSales();
    const close = queueClose();

    expect(await pressClose(close.id)).toMatchObject({ sent: false, left: 3 });
    expect(statuses()).toEqual(['pending', 'pending', 'pending']);
    expect(sent('close')).toEqual([]);

    comeBack();
    expect(await pressClose(close.id)).toEqual({ sent: true });
    expect(server.paid).toEqual(['501', '502', '503']);
    expect(server.log.slice(-1)).toEqual(['close:10']);
  });

  it('stops at the sale that dropped, and holds the close until the cashier sends it', async () => {
    const [first] = threeSales();
    queueClose();
    dropDuringFirstSale();

    await startAutoSync();
    expect(sent('order')).toHaveLength(1);
    expect(statuses()).toEqual(['failed', 'pending', 'pending']);

    comeBack();
    await pass(60 * MINUTE);
    expect(server.orders).toEqual(['second', 'third']);
    expect(server.closes).toHaveLength(0);

    await retrySale(first.id);
    await pass(MINUTE / 2);
    expect(server.orders).toEqual(['second', 'third', 'first']);
    expect(server.closes).toHaveLength(1);
  });

  it('sends a dropped sale with Sync all, and then the close', async () => {
    threeSales();
    queueClose();
    dropDuringFirstSale();
    await syncAll();
    expect(sent('order')).toHaveLength(1);

    comeBack();
    await syncAll();
    expect(server.orders).toEqual(['first', 'second', 'third']);
    expect(server.closes).toHaveLength(1);
  });

  it("lets the close's own button go past a sale that had no answer", async () => {
    queueOrder('dropped');
    const close = queueClose();
    dropDuringFirstSale();
    await startAutoSync();
    comeBack();
    await pass(10 * MINUTE);
    expect(sent('close')).toEqual([]);

    expect(await pressClose(close.id)).toEqual({ sent: true });
    expect(server.closes).toHaveLength(1);
    expect(statuses()).toEqual(['failed']);
  });

  it('does not close past a sale that dropped during the same press', async () => {
    queueOrder('dropped');
    const close = queueClose();
    server.before = (call) => {
      if (call === 'order') throw droppedConnection();
    };

    expect(await pressClose(close.id)).toMatchObject({ sent: false, left: 1 });
    expect(sent('close')).toEqual([]);
    expect(await pressClose(close.id)).toEqual({ sent: true });
  });

  it.each([
    ['automatic sync', startAutoSync],
    ['Sync all', syncAll],
  ])('does not hold the close for a sale the server refused: %s', async (_name, send) => {
    server.before = (call, name) => {
      if (call === 'order' && name === 'second') throw apiError(400, 'Product not found');
    };
    threeSales();
    queueClose();
    await send();
    expect(server.orders).toEqual(['first', 'third']);
    expect(statuses()).toEqual(['failed']);
    expect(server.closes).toHaveLength(1);
  });

  it('treats a sale cut off by the time limit as one with no answer', async () => {
    const create = vi.spyOn(fakeTillClient(), 'createOrder').mockImplementation(() => {
      down = true;
      return new Promise(() => undefined);
    });
    down = false;
    threeSales();
    queueClose();
    await startAutoSync();
    await pass(2 * MINUTE);
    expect(create).toHaveBeenCalledTimes(1);
    expect(statuses()).toEqual(['failed', 'pending', 'pending']);

    create.mockRestore();
    comeBack();
    await pass(10 * MINUTE);
    expect(server.orders).toEqual(['second', 'third']);
    expect(server.closes).toHaveLength(0);
  });

  it('charges one order when the first answer arrives after a Retry', async () => {
    comeBack();
    const { createOrder } = fakeTillClient();
    let answerLate = (): void => undefined;
    vi.spyOn(fakeTillClient(), 'createOrder').mockImplementationOnce(async (request) => {
      const created = await createOrder(request);
      await new Promise<void>((resolve) => {
        answerLate = resolve;
      });
      return created;
    });
    const slow = vi.spyOn(fakeTillClient(), 'createOrder');
    const sale = queueOrder('late');
    await startAutoSync();
    await pass(MINUTE);
    expect(statuses()).toEqual(['failed']);

    slow.mockImplementationOnce(async (request) => {
      const created = await createOrder(request);
      answerLate();
      await pass(0);
      return created;
    });
    await retrySale(sale.id);

    expect(server.orders).toHaveLength(2);
    expect(new Set(server.paid).size).toBe(1);
    expect(orders.getState().queue).toEqual([]);
  });
});

describe('a till whose sign-in has expired', () => {
  it('keeps every entry and sale waiting, and sends them after signing in', async () => {
    let signedIn = false;
    server.before = () => {
      if (!signedIn) throw apiError(401, 'Unauthorized');
    };
    queueOrder('sale');
    queueEntry('entry-1');
    queueEntry('entry-2');
    queueClose();
    await startAutoSync();
    await pass(60 * MINUTE);
    expect(cash.getState().queue).toMatchObject([{ status: 'pending' }, { status: 'pending' }]);
    expect(orders.getState().queue).toMatchObject([{ status: 'pending' }]);

    signedIn = true;
    await pass(5 * MINUTE);
    expect(server.orders).toEqual(['sale']);
    expect(server.entries).toHaveLength(2);
    expect(server.closes).toHaveLength(1);
  });

  it('marks an entry failed when the server refuses the PIN sign-in it was made with', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(401, 'PIN sign-in has expired: enter your PIN again');
    };
    queueEntry('entry-1');
    await startAutoSync();
    expect(cash.getState().queue).toMatchObject([{ status: 'failed' }]);
  });

  it('gives up on an entry that alone gets a 401, so it cannot hold the close for ever', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(401, 'Unauthorized');
    };
    queueEntry('entry-1');
    queueClose();
    await startAutoSync();
    await pass(40 * MINUTE);
    expect(cash.getState().queue).toMatchObject([{ status: 'failed' }]);
    expect(server.closes).toHaveLength(1);
  });
});

describe('a close whose answer was lost', () => {
  /** The server closes the session, and the answer never arrives. */
  const loseTheAnswer = () => {
    const { closeSession } = fakeTillClient();
    vi.spyOn(fakeTillClient(), 'closeSession').mockImplementationOnce(async (request) => {
      await closeSession(request);
      throw droppedConnection();
    });
  };

  it('is done once the server answers the second send', async () => {
    loseTheAnswer();
    queueClose();
    await startAutoSync();
    await pass(5 * MINUTE);
    expect(sent('close')).toHaveLength(2);
    expect(server.closes).toHaveLength(1);
    expect(closes.getState().queue).toEqual([]);
  });

  it('keeps who counted with it, and when', async () => {
    server.open = false;
    server.closes.push({ id: String(TEST_SESSION_ID), closingFloat: 90 });
    const close = queueClose();
    useEmployeeSessionStore.getState().endSession();
    await startAutoSync();
    expect(closes.getState().queue).toHaveLength(1);
    expect(closes.getState().receipts).toEqual([]);
    signInForClose(TEST_SESSION_ID, '7');
    await pass(MINUTE);
    expect(closes.getState().receipts).toMatchObject([
      { scope: { userId: '7' }, countedAt: close.queuedAt, kind: 'difference' },
    ]);
  });

  it('records a discrepancy for the cashier when the session was closed with another count', async () => {
    queueEntry('lira', { currency: 'LBP', amount: 895000 });
    await startAutoSync();
    server.open = false;
    server.closes.push({ id: String(TEST_SESSION_ID), closingFloat: 90 });
    queueClose([{ currency: 'LBP', counted: 5000 }]);
    await pass(MINUTE);
    expect(closes.getState().queue).toEqual([]);
    expect(closes.getState().receipts).toMatchObject([{ kind: 'difference' }]);
  });

  it('says nothing when the server has the same count', async () => {
    loseTheAnswer();
    queueClose();
    await startAutoSync();
    await pass(5 * MINUTE);
    expect(closes.getState().receipts).toEqual([]);
  });
});

describe('a till that stopped while it was sending a sale', () => {
  const stopWhileSending = (serverOrderId?: string) => {
    const sale = queueOrder('cut off');
    orders.getState().retry(sale.id);
    if (serverOrderId) orders.getState().recordServerOrderId(sale.id, serverOrderId);
  };

  it('leaves the sale to the cashier, and holds the close, when the server may have it', async () => {
    stopWhileSending();
    queueClose();
    await startAutoSync();
    await pass(10 * MINUTE);
    expect(sent('order')).toEqual([]);
    expect(orders.getState().queue).toMatchObject([{ status: 'failed', unanswered: true }]);
    expect(server.closes).toHaveLength(0);
  });

  it('charges the order the server already gave an id', async () => {
    stopWhileSending('501');
    await startAutoSync();
    expect(sent('order')).toEqual([]);
    expect(server.paid).toEqual(['501']);
    expect(orders.getState().queue).toEqual([]);
  });
});

describe('an answer that comes too late to charge', () => {
  /** Creates the order at once, but gives its answer only when told. */
  const answerOrderLate = () => {
    const { createOrder } = fakeTillClient();
    let answer = (): void => undefined;
    vi.spyOn(fakeTillClient(), 'createOrder').mockImplementationOnce(async (request) => {
      const created = await createOrder(request);
      await new Promise<void>((resolve) => {
        answer = resolve;
      });
      return created;
    });
    return async () => {
      answer();
      await pass(0);
    };
  };

  it('charges nothing more once the Retry has finished the sale', async () => {
    server.forgetsKeys = true;
    const answer = answerOrderLate();
    const sale = queueOrder('late');
    await startAutoSync();
    await pass(MINUTE);
    const { result } = renderHook(() => useOfflineQueue());
    await act(async () => {
      await result.current.retry(sale.id);
    });
    expect(server.paid).toEqual(['502']);

    await answer();
    expect(sent('charge')).toHaveLength(1);
    expect(server.paid).toEqual(['502']);
  });

  it('does not charge a sale that was cleared while it was being sent', async () => {
    const answer = answerOrderLate();
    queueOrder('cleared');
    await startAutoSync();
    const { result } = renderHook(() => useOfflineQueue());
    act(() => result.current.clear());

    await answer();
    expect(sent('charge')).toEqual([]);
  });
});

describe('what the server says about a payment key', () => {
  it('waits when the first charge is still being processed, and holds the close', async () => {
    let processing = true;
    server.before = (call) => {
      if (call === 'charge' && processing) throw keyConflict(STILL_PROCESSING);
    };
    queueOrder('1');
    queueClose();
    await startAutoSync();
    expect(orders.getState().queue).toMatchObject([{ status: 'pending', serverOrderId: '501' }]);
    expect(server.closes).toHaveLength(0);

    processing = false;
    await pass(5 * MINUTE);
    expect(server.paid).toEqual(['501']);
    expect(orders.getState().queue).toEqual([]);
    expect(server.closes).toHaveLength(1);
  });

  it('takes a key that already paid another order as a sale that is settled', async () => {
    const sale = queueOrder('paid on another order');
    orders.getState().recordServerOrderId(sale.id, '502');
    server.paymentKeys.set(sale.idempotencyKey ?? '', '501');
    await startAutoSync();
    expect(server.paid).toEqual([]);
    expect(orders.getState().queue).toEqual([]);
  });
});

describe('how long an entry is tried', () => {
  it('keeps an entry that gets a 500 for half an hour before its close goes without it', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(500, 'Internal error');
    };
    queueEntry('bad');
    queueClose();
    await startAutoSync();
    await pass(29 * MINUTE);
    expect(sent('entry').length).toBeGreaterThan(5);
    expect(cash.getState().queue).toMatchObject([{ status: 'pending' }]);
    expect(server.closes).toHaveLength(0);

    server.before = () => undefined;
    await pass(5 * MINUTE);
    expect(server.entries).toHaveLength(1);
    expect(server.closes).toHaveLength(1);
  });

  it('stops at the first cash entry that gets no answer', async () => {
    const create = vi
      .spyOn(fakeTillClient(), 'createRegisterEntry')
      .mockImplementation(() => new Promise(() => undefined));
    queueEntry('1');
    queueEntry('2');
    queueEntry('3');
    server.before = (call) => {
      if (call === 'sessions' && create.mock.calls.length > 0) throw droppedConnection();
    };
    await startAutoSync();
    await pass(MINUTE);
    await pass(10_000);
    expect(create).toHaveBeenCalledTimes(1);
    expect(cash.getState().queue.map((entry) => entry.status)).toEqual(['pending', 'pending', 'pending']);
  });

  it('never loses an entry without an id to an outage', async () => {
    server.before = () => {
      throw droppedConnection();
    };
    queueEntry(null, { amount: 5 });
    await startAutoSync();
    await pass(20 * MINUTE);
    expect(cash.getState().queue).toMatchObject([{ status: 'failed', retries: 0 }]);
  });
});

describe('creating orders fails while everything else works', () => {
  beforeEach(() => {
    server.before = (call) => {
      if (call === 'order') throw apiError(500, 'Failed to create order');
    };
  });

  const waiting = (): number => orders.getState().queue.filter((sale) => sale.status === 'pending').length;

  it.each([
    ['automatic sync', startAutoSync],
    ['Sync all', syncAll],
  ])('stops at the first sale and leaves the rest waiting: %s', async (_name, send) => {
    for (const notes of ['1', '2', '3', '4']) queueOrder(notes);
    queueEntry('entry-1');
    await send();
    expect(sent('order')).toHaveLength(1);
    expect(orders.getState().queue).toMatchObject([
      { status: 'failed', unanswered: true },
      { status: 'pending' },
      { status: 'pending' },
      { status: 'pending' },
    ]);
    expect(server.entries).toHaveLength(1);
  });

  it('gives up few sales in an hour, and sends the rest by itself afterwards', async () => {
    for (let i = 0; i < 20; i += 1) queueOrder(String(i));
    await startAutoSync();
    await pass(60 * MINUTE);
    expect(waiting()).toBeGreaterThanOrEqual(14);

    const left = waiting();
    server.before = () => undefined;
    await pass(16 * MINUTE);
    expect(waiting()).toBe(0);
    expect(server.paid).toHaveLength(left);
  });

  it('goes on past one sale that alone gets a 500', async () => {
    server.before = (call, name) => {
      if (call === 'order' && name === 'bad') throw apiError(500, 'Failed to create order');
    };
    queueOrder('bad');
    queueOrder('good 1');
    queueOrder('good 2');
    await startAutoSync();
    await pass(MINUTE);
    expect(server.orders).toEqual(['good 1', 'good 2']);
    expect(orders.getState().queue).toMatchObject([{ status: 'failed' }]);
  });
});

describe('the session list fails while everything else works', () => {
  beforeEach(() => {
    server.before = (call) => {
      if (call === 'sessions') throw apiError(500, 'Failed to list sessions');
    };
  });

  it('sends a sale, a cash entry and a close by their own buttons', async () => {
    const sale = queueOrder('1');
    const entry = queueEntry('entry-1');
    const close = queueClose();
    const { result } = renderHook(() => useOfflineQueue());
    await act(async () => {
      expect(await result.current.retry(sale.id)).toBe(true);
      expect(await result.current.retryCashMovement(entry.id)).toBe(true);
      expect(await result.current.retrySessionClose(close.id)).toEqual({ sent: true });
    });
    expect(server.paid).toEqual(['501']);
    expect(server.entries).toHaveLength(1);
    expect(server.closes).toHaveLength(1);
  });

  it('still does not count a failed try of an entry while the list does not answer', async () => {
    const entry = queueEntry('entry-1');
    server.before = () => {
      throw apiError(500, 'Internal error');
    };
    const { result } = renderHook(() => useOfflineQueue());
    await act(async () => {
      await result.current.retryCashMovement(entry.id);
    });
    expect(cash.getState().queue).toMatchObject([{ status: 'pending', failedAttempts: 0 }]);
  });
});
