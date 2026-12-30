import { useCashMovementQueueStore as cash } from '../../shared/stores/cashMovementQueueStore';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSessionCloseQueueStore as store } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { closeSessionWithFallback, CloseIdentityError } from './closeSessionWorkflow';
import { signInForClose } from './closeTestIdentity';
import { sendOneClose } from '../offline-queue/sendQueues';
import { retrySessionClose, syncPendingSessionCloses } from './sessionCloseQueueSync';

const payload = {
  sessionId: 42,
  closingFloat: 95,
  expected: 100,
  variance: -5,
  counts: [{ currency: 'KWD', counted: 0 }],
};
const current = (id = '42', location = '4') =>
  Response.json({ has_open_session: true, session: { id, location_id: location } });
const ack = (replayed = true) =>
  Response.json({ message: 'Session closed successfully', replayed });
const fetch = vi.fn<typeof globalThis.fetch>();
const enqueue = () => store.getState().enqueue(payload);
const submit = () => closeSessionWithFallback({ payload, isFormMounted: () => true });

beforeEach(() => {
  clearTestBusinessToken();
  signInForClose(42);
  store.setState({ queue: [], receipts: [] });
  cash.setState({ queue: [] });
  vi.stubGlobal('fetch', fetch.mockReset());
});

afterEach(() => {
  vi.unstubAllGlobals();
  clearTestBusinessToken();
});

function expectBound(mode: string) {
  expect(fetch).toHaveBeenCalledTimes(2);
  const [[read, lookup], [write, post]] = fetch.mock.calls;
  expect(String(read)).toMatch(/\/sessions\/current$/);
  expect(lookup?.method).toBe('GET');
  expect(String(write)).toMatch(/\/sessions\/42\/bound-close$/);
  expect(post?.method).toBe('POST');
  expect(new Headers(post?.headers).get('X-Business-Id')).toBe('101');
  expect(JSON.parse(String(post?.body))).toEqual({
    id: '42',
    mode,
    expected_staff_id: '1',
    expected_location_id: '4',
    terminal_id: '2',
    locationless: false,
    closing_float: 95,
    counts: payload.counts,
  });
}

it('binds a direct submission to the freshly verified original drawer', async () => {
  fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(ack(false));
  await expect(submit()).resolves.toEqual({ status: 'online' });
  expectBound('verified_current');
  expect(store.getState().latest()).toEqual([]);
});

it('releases a direct claim before exiting after a PIN change and lost response', async () => {
  await expect(
    closeSessionWithFallback({
      payload,
      resolveSessionId: async () => 42,
      closeSession: async () => {
        signInForClose(42, '9');
        throw new TypeError('Failed to fetch');
      },
    })
  ).rejects.toBeInstanceOf(CloseIdentityError);
  expect(store.getState().latest()).toMatchObject([
    { status: 'pending', payload, scope: { userId: '8' } },
  ]);
});

it.each([403, 404, 409])(
  'retains the direct submission for review after HTTP %s',
  async (status) => {
    fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(new Response(null, { status }));
    await expect(submit()).rejects.toMatchObject({ statusCode: status });
    expectBound('verified_current');
    expect(store.getState().latest()).toMatchObject([{ status: 'failed', payload }]);
  }
);

it('allows editing after a first validation refusal', async () => {
  fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(new Response(null, { status: 400 }));
  await expect(submit()).rejects.toMatchObject({ statusCode: 400 });
  expect(store.getState().latest()).toEqual([]);
});

it('uses a matching current read for a queued first close', async () => {
  const entry = enqueue();
  fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(ack(false));
  await expect(retrySessionClose(entry.id)).resolves.toBe(true);
  expectBound('verified_current');
});

it.each([
  () => Response.json({ has_open_session: false }),
  () => current('43'),
  () => current('42', '5'),
  () => Response.json({}),
  () => new Response(null, { status: 403 }),
  () => new Response(null, { status: 404 }),
  () => {
    throw new TypeError('Failed to fetch');
  },
])('requires a closed snapshot without a matching current drawer %#', async (response) => {
  const entry = enqueue();
  fetch.mockImplementationOnce(async () => response()).mockResolvedValueOnce(ack());
  expect(await retrySessionClose(entry.id)).toBe(true);
  expectBound('closed_only');
  await store.persist.rehydrate();
  expect(store.getState().receipts).toMatchObject([
    { id: entry.id, kind: 'replay', scope: entry.scope },
  ]);
});

it('automatically recovers the old close while leaving the successor untouched', async () => {
  const entry = enqueue();
  signInForClose(43);
  const successor = useRegisterSessionStore.getState().activeSession;
  fetch.mockResolvedValueOnce(current('43')).mockResolvedValueOnce(ack());
  expect(await syncPendingSessionCloses()).toEqual({ attempted: 1, synced: 1, failed: 0 });
  expectBound('closed_only');
  expect(useRegisterSessionStore.getState().activeSession).toBe(successor);
  expect(store.getState().receipts).toMatchObject([{ id: entry.id, kind: 'replay' }]);
});

it.each([400, 403, 404, 409, 200])(
  'does not resolve an uncertain submission on a refusal or false replay flag %s',
  async (status) => {
    const entry = enqueue();
    fetch
      .mockResolvedValueOnce(current('43'))
      .mockResolvedValueOnce(status === 200 ? ack(false) : new Response(null, { status }))
      .mockResolvedValueOnce(Response.json({ sessions: [] }));
    expect(await retrySessionClose(entry.id)).toBe(false);
    await store.persist.rehydrate();
    expect(store.getState().queue).toMatchObject([
      { id: entry.id, payload, status: status === 200 ? 'pending' : 'failed' },
    ]);
    expect(store.getState().receipts).toEqual([]);
    expect(fetch.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(1);
  }
);

it.each([
  null,
  {},
  [null],
  [{ currency: 'KWD' }],
  [{ currency: 'KWD', counted: null }],
  [{ currency: 'KWD', counted: '0' }],
])('does not map corrupt counts into an omitted value %#', async (counts) => {
  const entry = enqueue();
  store.setState({
    queue: [JSON.parse(JSON.stringify({ ...entry, payload: { ...payload, counts } }))],
  });
  await expect(retrySessionClose(entry.id)).resolves.toBe(false);
  expect(fetch).not.toHaveBeenCalled();
  expect(store.getState().latest()[0].payload.counts).toEqual(counts);
});

it.each(['pin', 'replacement', 'generation', 'same id'])(
  'rechecks the exact claim and identity after discovery (%s)',
  async (change) => {
    const entry = enqueue();
    fetch.mockImplementationOnce(async () => {
      if (change === 'pin') {
        signInForClose(42, '9');
        signInForClose(42);
      } else if (change === 'replacement') {
        store.setState({ queue: [{ ...entry, payload: { ...payload, closingFloat: 77 } }] });
      } else if (change === 'same id') signInForClose(42);
      else store.getState().retry(entry.id);
      return current();
    });
    expect(await retrySessionClose(entry.id)).toBe(false);
    expect(fetch).toHaveBeenCalledOnce();
    const [row] = store.getState().latest();
    expect(row.status).toBe(change === 'generation' ? 'syncing' : 'pending');
    expect(row.payload.closingFloat).toBe(change === 'replacement' ? 77 : 95);
  }
);

it.each(['direct', 'queued'])(
  'settles a late %s success only for its original drawer',
  async (kind) => {
    let release!: () => void;
    const response = new Promise<Response>((resolve) => {
      release = () => resolve(ack());
    });
    fetch.mockResolvedValueOnce(current()).mockImplementationOnce(() => response);
    const pending =
      kind === 'direct'
        ? expect(submit()).rejects.toBeInstanceOf(CloseIdentityError)
        : expect(retrySessionClose(enqueue().id)).resolves.toBe(true);
    await vi.waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
    const [entry] = store.getState().latest();
    signInForClose(43);
    const next = useRegisterSessionStore.getState().activeSession;
    release();
    await pending;
    await store.persist.rehydrate();
    expect(store.getState().latest()).toEqual([]);
    expect(store.getState().receipts).toMatchObject([
      { id: entry.id, kind: 'replay', scope: entry.scope },
    ]);
    expect(useRegisterSessionStore.getState().activeSession).toBe(next);
  }
);

it.each(['transport', 'denial', 'ack'])(
  'releases only the original retry after the PIN changes during POST (%s)',
  async (outcome) => {
    const entry = enqueue();
    fetch.mockResolvedValueOnce(current()).mockImplementationOnce(async () => {
      signInForClose(42, '9');
      if (outcome === 'transport') throw new TypeError('Failed to fetch');
      return outcome === 'denial' ? new Response(null, { status: 403 }) : ack();
    });
    expect(await retrySessionClose(entry.id)).toBe(false);
    await store.persist.rehydrate();
    expect(store.getState().latest()).toMatchObject([
      { id: entry.id, scope: entry.scope, status: outcome === 'denial' ? 'failed' : 'pending' },
    ]);
    expect(store.getState().receipts).toEqual([]);
  }
);

function stageCash(sessionId = 42, businessId = '101', payloadId = sessionId) {
  const claim = cash.getState().enqueue({
    action: 'paid_out', businessId, sessionId, reserve: true,
    payload: {
      session_id: payloadId, branch_id: 4, employee_id: 8, amount: 4, client_entry_id: 'not-yet-settled',
    },
  });
  cash.getState().requeueStalled();
  return claim;
}

it.each(['direct', 'automatic', 'manual'])('cannot close past a staged cash hold (%s)', async mode => {
  stageCash();
  await cash.persist.rehydrate();
  fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(ack(false));
  if (mode === 'direct') {
    await expect(submit()).rejects.toThrow();
    expect(store.getState().latest()).toEqual([]);
  } else {
    const entry = enqueue();
    if (mode === 'manual') expect(await retrySessionClose(entry.id)).toBe(false);
    else expect((await syncPendingSessionCloses()).synced).toBe(0);
    expect(store.getState().latest()).toMatchObject([{ id: entry.id, payload }]);
  }
  expect(fetch.mock.calls.some(([, options]) => options?.method === 'POST')).toBe(false);
  expect(cash.getState().latest()).toMatchObject([{ status: 'failed', retries: 1 }]);
});

it.each(['direct', 'manual'])('rechecks the exact staged cash payload after the last lookup (%s)', async mode => {
  const entry = stageCash(43, '101', 42);
  const key = 'pos-cash-movement-queue:101:queue:' + entry.id;
  const row = localStorage.getItem(key);
  if (!row) throw new Error('Missing staged row');
  const legacy = { ...JSON.parse(row), staged: undefined };
  localStorage.setItem(key, JSON.stringify(legacy));
  cash.getState().latest();
  fetch.mockImplementationOnce(async () => {
    localStorage.setItem(key, row);
    return current();
  }).mockResolvedValueOnce(ack(false));
  if (mode === 'direct') await expect(submit()).rejects.toThrow();
  else expect(await retrySessionClose(enqueue().id)).toBe(false);
  expect(fetch).toHaveBeenCalledTimes(1);
});

it('allows an exact closed snapshot replay even with a staged cash hold', async () => {
  stageCash();
  const entry = enqueue();
  fetch.mockResolvedValueOnce(current('43')).mockResolvedValueOnce(ack());
  expect(await retrySessionClose(entry.id)).toBe(true);
  expectBound('closed_only');
  expect(cash.getState().latest()).toHaveLength(1);
});

it('keeps unrelated staged entries and preserves ordinary cash handling', async () => {
  stageCash(43);
  stageCash(42, '202');
  cash.getState().enqueue({
    action: 'paid_out', payload: { branch_id: 4, session_id: 42, employee_id: 8, amount: 4, client_entry_id: 'ordinary-cash' },
  });
  fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(ack(false));
  await expect(submit()).resolves.toEqual({ status: 'online' });
  expectBound('verified_current');
  expect(cash.getState().latest()).toHaveLength(3);
});

it.each(['direct', 'manual', 'automatic', 'retry', 'anyway'])('blocks a first close with unresolved legacy cash (%s)', async mode => {
  const legacy = cash.getState().enqueue({
    action: 'paid_out',
    payload: { branch_id: 4, session_id: 42, employee_id: 8, amount: 4 },
  });
  cash.getState().markFailed(legacy.id, 'Failed to fetch');
  fetch.mockResolvedValueOnce(current()).mockResolvedValueOnce(ack(false));
  if (mode === 'direct') {
    await expect(submit()).rejects.toBeInstanceOf(CloseIdentityError);
    expect(store.getState().latest()).toEqual([]);
  } else {
    const entry = enqueue();
    if (mode === 'manual') expect(await retrySessionClose(entry.id)).toBe(false);
    else if (mode === 'automatic') expect((await syncPendingSessionCloses()).synced).toBe(0);
    else expect(await sendOneClose(entry.id, mode === 'anyway')).toEqual({ sent: false, left: 0 });
    expect(store.getState().latest()).toMatchObject([{ id: entry.id, payload }]);
  }
  expect(fetch.mock.calls.some(([, options]) => options?.method === 'POST')).toBe(false);
  expect(cash.getState().latest()).toMatchObject([{ id: legacy.id, status: 'failed', retries: 0 }]);
});

it.each([() => current('43'), () => Response.json({ has_open_session: false })])(
  'allows only a closed snapshot replay after positive drawer discovery with a legacy hold %#',
  async response => {
    const legacy = cash.getState().enqueue({
      action: 'paid_out',
      payload: { branch_id: 4, session_id: 42, employee_id: 8, amount: 4 },
    });
    const entry = enqueue();
    fetch.mockResolvedValueOnce(response()).mockResolvedValueOnce(ack());
    expect(await sendOneClose(entry.id, true)).toEqual({ sent: true });
    expectBound('closed_only');
    expect(cash.getState().latest()).toEqual([legacy]);
  }
);

it.each([
  () => Response.json({}),
  () => new Response(null, { status: 403 }),
  () => current('42', '5'),
  () => { throw new TypeError('Failed to fetch'); },
])('keeps held cash when current drawer discovery is inconclusive %#', async response => {
  const legacy = cash.getState().enqueue({
    action: 'paid_out',
    payload: { branch_id: 4, session_id: 42, employee_id: 8, amount: 4 },
  });
  const entry = enqueue();
  fetch.mockImplementationOnce(async () => response()).mockResolvedValueOnce(ack());
  expect(await retrySessionClose(entry.id)).toBe(false);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(store.getState().latest()).toMatchObject([{ id: entry.id, payload }]);
  expect(cash.getState().latest()).toEqual([legacy]);
});
