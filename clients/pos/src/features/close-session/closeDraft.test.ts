import { cacheCountCurrencies, offlineCurrencies } from './draftCurrencies';
import { processCashDrawerAction } from '../cash-drop/cashDrawerWorkflow';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { syncPendingCashMovements } from '../cash-drop/cashMovementQueueSync';
import { syncPendingOfflineOrders } from '../offline-queue/offlineQueueSync';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { installFakeLocks, removeFakeLocks } from '../../test/fakeLocks';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { forgetDrawer, rememberDrawer } from '../open-session/drawerAccess';
import { activeCloseScope } from './closeIdentity';
import { signInForClose } from './closeTestIdentity';
import { readCloseDraft, reviewCloseDraft, saveCloseDraft } from './closeDraft';

const lines = [
  { currency: 'JPY', minorUnits: 0, input: '0' },
  { currency: 'KWD', minorUnits: 3, input: '1.234' },
  { currency: 'EUR', minorUnits: 2, input: '' },
];
const second = [{ ...lines[0], input: '99' }, ...lines.slice(1)];
const post = vi.fn();
const metadata = vi.fn<() => Promise<Response>>();
const cash = vi.fn<() => Promise<Response>>();
const currencies = () =>
  Response.json({
    base_currency: { currency: 'JPY', minor_units: 0 },
    other_currencies: [
      { currency: 'KWD', minor_units: 3 },
      { currency: 'EUR', minor_units: 2 },
    ],
  });
const denied = () => Response.json({ error: 'Forbidden' }, { status: 403 });
const store = useSessionCloseQueueStore;

function open(id = 42, employee = '8', account = 1, business = 101) {
  clearTestBusinessToken();
  signInForClose(id, employee, account, business);
  const scope = activeCloseScope();
  if (!scope) throw new Error('Missing test identity');
  useRegisterSessionStore.getState().setActiveSession({ id, scope, openingFloat: 100 });
  rememberDrawer(scope);
  return scope;
}

beforeEach(() => {
  vi.clearAllMocks();
  cash.mockImplementation(async () => denied());
  metadata.mockImplementation(async () => currencies());
  store.setState({ queue: [], receipts: [] });
  useCashMovementQueueStore.setState({ queue: [] });
  useOfflineQueueStore.setState({ queue: [], online: true });
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (url.endsWith('/sessions')) return Response.json({ sessions: [] });
    if (url.endsWith('/sessions/current'))
      return Response.json({
        has_open_session: true,
        session: { id: '42', location_id: '4' },
      });
    if (url.endsWith('/42/cash')) return cash();
    if (url.endsWith('/42/count-currencies')) return metadata();
    if (url.endsWith('/42/bound-close') && typeof init?.body === 'string') {
      post(JSON.parse(init.body));
      return Response.json({ message: 'Closed', replayed: false });
    }
    throw new Error('Unexpected request');
  });
});

afterEach(() => {
  clearTestBusinessToken();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
});

it('refuses a new draft without positive ownership of the send lease', async () => {
  const scope = open();
  removeFakeLocks();
  const write = localStorage.setItem.bind(localStorage);
  const denied = vi.spyOn(localStorage, 'setItem').mockImplementation((key, text) => {
    if (key === 'pos-sending:101') throw new Error('Storage unavailable');
    write(key, text);
  });
  try {
    await expect(saveCloseDraft(scope, lines, null)).rejects.toThrow();
    expect(readCloseDraft(scope)).toBeNull();
    expect(store.getState().latest()).toEqual([]);
  } finally {
    denied.mockRestore();
    installFakeLocks();
  }
});

it('restores a never sent count after restart, drains and waits for explicit review', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  expect(readCloseDraft(open())).toEqual(draft);
  expect(store.getState().latest()).toEqual([]);
  expect(cash).not.toHaveBeenCalled();
  const review = await reviewCloseDraft(scope, draft);
  expect(review.count.kind).toBe('blind');
  expect(review.counts).toEqual(lines);
  expect(post).not.toHaveBeenCalled();
  expect(readCloseDraft(scope)).toEqual(draft);
  await review.confirm(() => true);
  expect(post).toHaveBeenCalledWith(
    expect.objectContaining({
      closing_float: 0,
      counts: [{ currency: 'KWD', counted: 1.234 }],
    }),
  );
  expect(readCloseDraft(open())).toBeNull();
});

it('reviews and sends a saved count once a refused undo has been dismissed', async () => {
  const scope = open();
  const cashQueue = useCashMovementQueueStore.getState;
  const { id } = cashQueue().enqueue({
    action: 'void',
    payload: { branch_id: 4, session_id: 42, employee_id: 8, amount: 7, client_entry_id: 'undo-0001' },
  });
  cashQueue().markFailed(id, 'Refused', 'register_entry_reviewed');
  const draft = await saveCloseDraft(scope, lines, null);
  await expect(reviewCloseDraft(scope, draft)).rejects.toThrow();
  cashQueue().dismissUndo(id);
  const review = await reviewCloseDraft(scope, draft);
  await review.confirm(() => true);
  expect(post).toHaveBeenCalledOnce();
  expect(readCloseDraft(open())).toBeNull();
});

it.each(['PIN', 'session', 'account', 'business', 'access'] as const)(
  'isolates a saved count on %s change',
  async (change) => {
    const scope = open();
    const draft = await saveCloseDraft(scope, lines, null);
    const other = open(
      change === 'session' ? 43 : 42,
      change === 'PIN' ? '9' : '8',
      change === 'account' ? 2 : 1,
      change === 'business' ? 202 : 101,
    );
    if (change === 'access') forgetDrawer(other);
    expect(readCloseDraft(scope)).toBeNull();
    expect(readCloseDraft(other)).toBeNull();
    await expect(reviewCloseDraft(scope, draft)).rejects.toThrow();
    expect(post).not.toHaveBeenCalled();
    expect(readCloseDraft(open())).toEqual(draft);
  },
);

it('refuses a silent storage failure', async () => {
  const scope = open();
  const refused = vi.spyOn(localStorage, 'setItem').mockImplementation(() => {
    throw new Error('Quota exceeded');
  });
  await expect(saveCloseDraft(scope, lines, null)).rejects.toThrow();
  refused.mockRestore();
  expect(readCloseDraft(scope)).toBeNull();
  expect(store.getState().latest()).toEqual([]);
});

it('keeps a concurrent tab edit and refuses stale saves and confirmations', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  const review = await reviewCloseDraft(scope, draft);
  const results = await Promise.allSettled([
    saveCloseDraft(scope, second, draft.revision),
    saveCloseDraft(scope, lines, draft.revision),
  ]);
  expect(results.map((r) => r.status)).toEqual(['fulfilled', 'rejected']);
  await expect(review.confirm(() => true)).rejects.toThrow();
  expect(readCloseDraft(scope)?.counts).toEqual(second);
  expect(post).not.toHaveBeenCalled();
});

it.each([
  'identity',
  'precision',
  'currency',
  'grant',
  'revision',
  'view',
  'disconnected',
  'money',
  'unmounted',
])('keeps an unsent draft separate when the review changes (%s)', async (change) => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  const review = await reviewCloseDraft(scope, draft);
  if (change === 'identity') open(43);
  if (change === 'precision' || change === 'currency')
    metadata.mockResolvedValueOnce(
      Response.json({
        base_currency: { currency: 'JPY', minor_units: 0 },
        other_currencies: [
          { currency: 'KWD', minor_units: change === 'precision' ? 2 : 3 },
          { currency: change === 'currency' ? 'USD' : 'EUR', minor_units: 2 },
        ],
      }),
    );
  if (change === 'grant') metadata.mockResolvedValueOnce(denied());
  if (change === 'revision') useRegisterSessionStore.setState((s) => ({ cashRevision: s.cashRevision + 1 }));
  if (change === 'view') cash.mockResolvedValueOnce(Response.json({ cash: { currency: 'JPY' } }));
  if (change === 'disconnected') cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  if (change === 'money') {
    const entry = useCashMovementQueueStore.getState().enqueue({
      action: 'paid_out',
      payload: { branch_id: 4, session_id: 42, employee_id: 8, currency: 'JPY', amount: 7 },
    });
    useCashMovementQueueStore.getState().markFailed(entry.id, 'Failed to fetch');
  }
  await expect(review.confirm(() => change !== 'unmounted')).rejects.toThrow();
  expect(post).not.toHaveBeenCalled();
  expect(readCloseDraft(open())).toEqual(draft);
  expect(store.getState().latest()).toEqual([]);
});

it('never replaces an uncertain close or sends its draft', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  store.getState().reserve({ closingFloat: 12 }, scope);
  expect(readCloseDraft(scope)).toBeNull();
  await expect(saveCloseDraft(scope, second, draft.revision)).rejects.toThrow();
  await expect(reviewCloseDraft(scope, draft)).rejects.toThrow();
  expect(post).not.toHaveBeenCalled();
  expect(store.getState().latest()).toHaveLength(1);
});

it('keeps the draft when durable reservation is refused and does not dispatch', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  const review = await reviewCloseDraft(scope, draft);
  const write = localStorage.setItem.bind(localStorage);
  const refuse = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (key.includes(':closes:')) throw new Error('Quota exceeded');
    write(key, value);
  });
  await expect(review.confirm(() => true)).rejects.toThrow();
  refuse.mockRestore();
  expect(post).not.toHaveBeenCalled();
  expect(readCloseDraft(scope)).toEqual(draft);
  expect(store.getState().latest()).toEqual([]);
});

it('rejects malformed saved quantities, omitted base and duplicate entries', async () => {
  const scope = open();
  for (const invalid of [
    [{ ...lines[0], input: '' }],
    [{ ...lines[0], input: '0.01' }],
    [...lines, lines[0]],
    [{ ...lines[1], input: '2.0009' }],
  ])
    await expect(saveCloseDraft(scope, invalid, null)).rejects.toThrow();
  expect(readCloseDraft(scope)).toBeNull();
});

it('keeps only typed quantities and precision through an uncertain submission', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  const review = await reviewCloseDraft(scope, draft);
  post.mockImplementationOnce(() => {
    throw new TypeError('Failed to fetch');
  });
  await expect(review.confirm(() => true)).resolves.toEqual({ status: 'queued' });
  const [entry] = store.getState().latest();
  expect(entry.payload).toEqual({
    sessionId: 42,
    closingFloat: 0,
    counts: [{ currency: 'KWD', counted: 1.234 }],
  });
  store.getState().markSynced(entry.id);
  expect(readCloseDraft(open())).toBeNull();
});

it('does not overwrite an earlier draft when a single storage read fails', async () => {
  const scope = open();
  const original = await saveCloseDraft(scope, lines, null);
  const read = localStorage.getItem.bind(localStorage);
  let refused = false;
  const blocked = vi.spyOn(localStorage, 'getItem').mockImplementation((key) => {
    if (!refused && key.startsWith('pos-unsent-drawer-count:')) {
      refused = true;
      throw new DOMException('Access denied', 'SecurityError');
    }
    return read(key);
  });
  try {
    await expect(saveCloseDraft(scope, second, null)).rejects.toThrow();
    expect(refused).toBe(true);
    expect(readCloseDraft(scope)).toEqual(original);
    expect(post).not.toHaveBeenCalled();
  } finally {
    blocked.mockRestore();
  }
});

it('releases the reservation without sending if storage refuses draft retirement', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  const review = await reviewCloseDraft(scope, draft);
  const remove = localStorage.removeItem.bind(localStorage);
  const blocked = vi.spyOn(localStorage, 'removeItem').mockImplementation((key) => {
    if (key.startsWith('pos-unsent-drawer-count:')) throw new DOMException('Denied', 'SecurityError');
    remove(key);
  });
  try {
    await expect(review.confirm(() => true)).rejects.toThrow();
    expect(readCloseDraft(scope)).toEqual(draft);
    expect(store.getState().latest()).toHaveLength(0);
    expect(post).not.toHaveBeenCalled();
  } finally {
    blocked.mockRestore();
  }
});

it.each([false, true])('does not save on a second denied access proof read (prior draft %s)', async prior => {
  const scope = open();
  const original = prior ? await saveCloseDraft(scope, lines, null) : null;
  const read = localStorage.getItem.bind(localStorage);
  let proofs = 0;
  const blocked = vi.spyOn(localStorage, 'getItem').mockImplementation((key) => {
    if (key.startsWith('pos-drawer-access:') && ++proofs === 2) {
      throw new DOMException('Access denied', 'SecurityError');
    }
    return read(key);
  });
  try {
    await expect(saveCloseDraft(scope, second, original?.revision ?? null)).rejects.toThrow();
    expect(proofs).toBe(2);
    expect(readCloseDraft(scope)).toEqual(original);
  } finally {
    blocked.mockRestore();
  }
});

it.each(['movement', 'cash retry', 'sale retry', 'different session'])(
  'rechecks a reviewed blind count after a completed %s leaves no queued rows', async change => {
    const scope = open();
    useCashDrawerStore.setState({ opened: true, sessionId: 42, scope });
    const draft = await saveCloseDraft(scope, lines, null);
    const review = await reviewCloseDraft(scope, draft);
    const send = vi.fn(async () => undefined);
    if (change === 'movement') {
      await processCashDrawerAction({
        action: 'drop', amountInput: '5', reason: 'safe', drawer: useCashDrawerStore.getState(),
        context: {
          employeeId: 8, operatorToken: 'test-operator', branchId: 4, terminalId: 2,
          activeSessionId: 42, resolveSessionId: async () => 42,
        },
        syncMovement: send,
        enqueueMovement: useCashMovementQueueStore.getState().enqueue,
      });
    } else if (change === 'sale retry') {
      useOfflineQueueStore.getState().enqueue({ sessionId: '42', items: [] });
      await submitInCloseTurn(() => syncPendingOfflineOrders(send));
    } else {
      useCashMovementQueueStore.getState().enqueue({
        action: 'paid_out',
        payload: { branch_id: 4, session_id: change === 'cash retry' ? 42 : 43,
          employee_id: 9, amount: 5, client_entry_id: 'first-payment' },
      });
      await submitInCloseTurn(() => syncPendingCashMovements(send));
    }
    expect(send).toHaveBeenCalledOnce();
    expect(useOfflineQueueStore.getState().latest()).toHaveLength(0);
    expect(useCashMovementQueueStore.getState().latest()).toHaveLength(0);
    if (change === 'different session') {
      await review.confirm(() => true);
      expect(post).toHaveBeenCalledOnce();
    } else {
      await expect(review.confirm(() => true)).rejects.toThrow();
      expect(post).not.toHaveBeenCalled();
      expect(readCloseDraft(scope)).toEqual(draft);
    }
  }
);

it.each(['sale', 'cash'])(
  'retains a queued %s when neither updating nor removing the reviewed revision works', async kind => {
    const scope = open();
    const draft = await saveCloseDraft(scope, lines, null);
    const review = await reviewCloseDraft(scope, draft);
    const send = vi.fn(async () => undefined);
    const sale = kind === 'sale';
    const queue = () => sale ? useOfflineQueueStore.getState().latest() : useCashMovementQueueStore.getState().latest();
    const drain = () => submitInCloseTurn(() => sale ? syncPendingOfflineOrders(send) : syncPendingCashMovements(send));
    if (sale) {
      useOfflineQueueStore.getState().enqueue({ sessionId: '42', items: [] });
    } else {
      useCashMovementQueueStore.getState().enqueue({
        action: 'paid_out',
        payload: { branch_id: 4, session_id: 42, employee_id: 9, amount: 5, client_entry_id: 'reviewed-drawer' },
      });
    }
    const original = structuredClone(queue());
    const key = 'pos-drawer-movement:101:42';
    const revision = localStorage.getItem(key);
    expect(revision).toBeTruthy();
    const write = localStorage.setItem.bind(localStorage);
    const remove = localStorage.removeItem.bind(localStorage);
    const put = vi.spyOn(localStorage, 'setItem').mockImplementation((name, text) => {
      if (name === key) throw new Error('Storage full');
      write(name, text);
    });
    const del = vi.spyOn(localStorage, 'removeItem').mockImplementation(name => {
      if (name === key) throw new Error('Removal blocked');
      remove(name);
    });
    try {
      expect(await drain()).toMatchObject({ attempted: 0, synced: 0, failed: 0 });
      expect(send).not.toHaveBeenCalled();
      expect(localStorage.getItem(key)).toBe(revision);
      expect(queue()).toEqual(original);
      await expect(review.confirm(() => true)).rejects.toThrow();
      expect(post).not.toHaveBeenCalled();
      expect(readCloseDraft(scope)).toEqual(draft);
    } finally {
      put.mockRestore();
      del.mockRestore();
    }
    expect(await drain()).toMatchObject({ attempted: 1, synced: 1 });
    expect(send).toHaveBeenCalledOnce();
    expect(queue()).toHaveLength(0);
    expect(localStorage.getItem(key)).not.toBe(revision);
  }
);

it('still sends sessionless sales while the reviewed drawer cannot record activity', async () => {
  const scope = open();
  const draft = await saveCloseDraft(scope, lines, null);
  const review = await reviewCloseDraft(scope, draft);
  const send = vi.fn(async () => undefined);
  useOfflineQueueStore.getState().enqueue({ sessionId: '0', items: [] }, { sessionId: 0 });
  const write = localStorage.setItem.bind(localStorage);
  const put = vi.spyOn(localStorage, 'setItem').mockImplementation((name, text) => {
    if (name.startsWith('pos-drawer-movement:')) throw new Error('Storage full');
    write(name, text);
  });
  try {
    await submitInCloseTurn(() => syncPendingOfflineOrders(send));
    expect(send).toHaveBeenCalledOnce();
    await review.confirm(() => true);
    expect(post).toHaveBeenCalledOnce();
  } finally {
    put.mockRestore();
  }
});

it.each(['sale', 'cash'])('does not claim a %s after a business change during the server probe', async kind => {
  open();
  const send = vi.fn(async () => undefined);
  const orders = useOfflineQueueStore.getState();
  const movements = useCashMovementQueueStore.getState();
  if (kind === 'sale') orders.enqueue({ sessionId: '42', items: [] });
  else movements.enqueue({
    action: 'paid_out',
    payload: { branch_id: 4, session_id: 42, employee_id: 9, amount: 5, client_entry_id: 'probe-change' },
  });
  vi.stubGlobal('fetch', async () => {
    open(42, '8', 1, 202);
    return Response.json({ sessions: [] });
  });
  await submitInCloseTurn(() => kind === 'sale' ? syncPendingOfflineOrders(send) : syncPendingCashMovements(send));
  expect(send).not.toHaveBeenCalled();
  open();
  expect(kind === 'sale' ? orders.latest() : movements.latest()).toMatchObject([{ status: 'pending', retries: 0 }]);
});

it.each(['revision', 'PIN', 'session'])('retains the server order without charging after a %s change during creation', async change => {
  open();
  const orders = useOfflineQueueStore.getState();
  const order = orders.enqueue({ sessionId: '42', items: [{ menuItemId: '7', name: 'Coffee', quantity: 1, unitPrice: 10 }] }, {
    tender: { paymentMethod: 'cash', localOrderId: 'original', amountPaid: 10 },
  });
  const create = vi.fn();
  const charge = vi.fn();
  vi.stubGlobal('fetch', async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.endsWith('/sessions')) return Response.json({ sessions: [] });
    if (url.endsWith('/orders')) {
      create();
      if (change === 'revision') localStorage.setItem('pos-drawer-movement:101:42', 'another-tab');
      else if (change === 'PIN') open(42, '9');
      else open(43);
      return Response.json({ order_id: '7' });
    }
    charge();
    return Response.json({});
  });
  await submitInCloseTurn(() => syncPendingOfflineOrders());
  expect(create).toHaveBeenCalledOnce();
  expect(charge).not.toHaveBeenCalled();
  expect(orders.latest()).toMatchObject([{ id: order.id, serverOrderId: '7' }]);
  open();
  await submitInCloseTurn(() => syncPendingOfflineOrders(undefined, { includeFailed: true }));
  expect(create).toHaveBeenCalledOnce();
  expect(charge).toHaveBeenCalledOnce();
  expect(orders.latest()).toEqual([]);
});

it('never writes a draft to another business if the tenant changes just before persistence', async () => {
  const original = open();
  const id = crypto.randomUUID();
  vi.spyOn(crypto, 'randomUUID').mockImplementationOnce(() => {
    open(42, '8', 1, 202);
    return id;
  });
  await expect(saveCloseDraft(original, lines, null)).rejects.toThrow();
  expect(readCloseDraft(open(42, '8', 1, 202))).toBeNull();
  expect(readCloseDraft(open())).toBeNull();
});

it('keeps currency metadata pinned to the verified business after a switch', () => {
  const original = open();
  const successor = open(42, '8', 1, 202);
  const current = [{ currency: 'USD', minorUnits: 2 }];
  cacheCountCurrencies(successor, current);
  expect(offlineCurrencies(original)).toBeNull();
  cacheCountCurrencies(original, lines);
  expect(offlineCurrencies(successor)).toEqual(current);
});
