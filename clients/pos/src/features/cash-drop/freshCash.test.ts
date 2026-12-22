import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { recoverCashReservations } from './cashReservation';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { processCashDrawerAction } from './cashDrawerWorkflow';
import { processCurrencySwap } from './currencySwapWorkflow';
import { openTradeDrawer, resetTradeDrawer } from './tradeFixture';
import { installFakeLocks, removeFakeLocks } from '../../test/fakeLocks';
import { drawerOwner, closeIdentity } from '../close-session/closeIdentity';
import { withDrawerTrade } from '../close-session/drawerTrade';
import { resolveOpenSessionId } from '../close-session/closeSessionWorkflow';
import { adoptDrawer } from '../open-session/registerDiscovery';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';

const cash = useCashMovementQueueStore;
const closes = useSessionCloseQueueStore;
const drawer = useCashDrawerStore;
const resolve = vi.fn<() => Promise<number>>();
const send = vi.fn<() => Promise<void>>();
const submit = (mode = 'drop') => {
  const common = {
    drawer: drawer.getState(),
    reason: 'Petty cash',
    context: {
      activeSessionId: 10, branchId: 1, terminalId: 2, employeeId: 3,
      operatorToken: 'signed.employee.token', resolveSessionId: resolve,
    },
    syncMovement: send, enqueueMovement: cash.getState().enqueue,
  };
  return mode === 'swap' ? processCurrencySwap({
    ...common,
    outAmountInput: '4', inAmountInput: '1.234',
    out: { code: 'USD', minorUnits: 2, isBase: true, isDrawerCurrency: true },
    into: { code: 'KWD', minorUnits: 3, rate: '0.3085', isBase: false, isDrawerCurrency: false },
  }) : processCashDrawerAction({
    ...common, action: mode === 'float' ? 'float' : 'drop', amountInput: '4',
  });
};

beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  resolve.mockReset().mockResolvedValue(10);
  send.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
  resetTradeDrawer();
});

it.each(['missing', 'lost'])('requires positive ownership when the storage lease is %s', async fault => {
  vi.useFakeTimers();
  removeFakeLocks();
  const write = localStorage.setItem.bind(localStorage);
  const put = vi.spyOn(localStorage, 'setItem').mockImplementation((name, text) => {
    if (fault === 'missing' && name === 'pos-sending:101') throw new Error('Full');
    write(name, text);
  });
  try {
    resolve.mockImplementationOnce(async () => {
      localStorage.removeItem('pos-sending:101');
      return 10;
    });
    const result = expect(submit()).rejects.toThrow();
    await vi.advanceTimersByTimeAsync(1000);
    await result;
    expect(resolve).toHaveBeenCalledTimes(fault === 'missing' ? 0 : 1);
    expect(send).not.toHaveBeenCalled();
    expect(cash.getState().latest()).toEqual([]);
  } finally {
    put.mockRestore();
    installFakeLocks();
  }
});

it.each(['drop', 'swap', 'float'])('rejects a pending close before %s including offline', async mode => {
  closes.getState().enqueue({ sessionId: 10, closingFloat: 6 });
  send.mockRejectedValue(new TypeError('Failed to fetch'));
  await expect(submit(mode)).rejects.toThrow();
  expect(send).not.toHaveBeenCalled();
  expect(cash.getState().queue).toEqual([]);
  expect(drawer.getState()).toMatchObject({ sessionId: 10, openingFloat: 100, movements: [] });
});

it.each(['PIN', 'business', 'drawer', 'late close', 'legacy', 'unknown', 'mismatch'])(
  'blocks a stale action under the turn after %s', async change => {
    resolve.mockImplementationOnce(async () => {
      if (change === 'PIN') openTradeDrawer(10, '9');
      if (change === 'business') openTradeDrawer(10, '3', 1, 'signed.employee.token', 202);
      if (change === 'drawer') openTradeDrawer(11);
      if (change === 'unknown') useRegisterSessionStore.getState().setStatus('unknown');
      if (change === 'late close') closes.getState().enqueue({ sessionId: 10, closingFloat: 6 }, { sessionId: 11 });
      if (change === 'legacy') localStorage.setItem('pos-session-close-queue:101', JSON.stringify({
        state: { queue: [{ id: 'old', payload: { sessionId: 10, closingFloat: 6 } }] },
      }));
      return change === 'mismatch' ? 11 : 10;
    });
    await expect(submit()).rejects.toThrow();
    expect(send).not.toHaveBeenCalled();
    expect(cash.getState().queue).toEqual([]);
    expect(drawer.getState().movements).toEqual([]);
  }
);

it.each(['drop', 'swap'])('reserves one durable %s and never mutates a successor on timeout', async mode => {
  send.mockImplementationOnce(async () => {
    const [claim] = cash.getState().latest();
    expect(claim.status).toBe('syncing');
    expect(JSON.parse(localStorage.getItem('pos-cash-movement-queue:101:queue:' + claim.id) ?? 'null')).toEqual(claim);
    openTradeDrawer(11);
    throw new TypeError('Failed to fetch');
  });
  await submit(mode);
  expect(cash.getState().latest()).toMatchObject([{ businessId: '101', sessionId: 10, userId: '3',
    locationId: 1, payload: { session_id: 10, amount: 4, operator_token: 'signed.employee.token' } }]);
  expect(drawer.getState()).toMatchObject({ sessionId: 11, movements: [] });
});

it('does not block a new drawer on an unrelated close, and pins the request business', async () => {
  closes.getState().enqueue({ sessionId: 11, closingFloat: 3 });
  await submit();
  expect(send).toHaveBeenCalledWith('drop', expect.objectContaining({ session_id: 10 }), '101');
  expect(drawer.getState().movements).toHaveLength(1);
  expect(cash.getState().latest()).toEqual([]);
});

it('never dispatches a timed out waiter when a preceding drain releases', async () => {
  vi.useFakeTimers();
  let release!: () => void;
  const earlier = submitInCloseTurn(() => new Promise<void>(done => { release = done; }));
  await vi.advanceTimersByTimeAsync(1000);
  const blocked = expect(submit()).rejects.toThrow();
  await vi.advanceTimersByTimeAsync(61000);
  release();
  await earlier;
  await blocked;
  expect(send).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([]);
});

it.each(['pos-scoped-session-closes:101', 'pos-session-close-queue:101'])('blocks on unreadable %s', async key => {
  const read = localStorage.getItem.bind(localStorage);
  const spy = vi.spyOn(localStorage, 'getItem').mockImplementation(name => {
    if (name === key) throw new Error('Access denied');
    return read(name);
  });
  try {
    await expect(submit()).rejects.toThrow();
  } finally {
    spy.mockRestore();
  }
  expect(send).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([]);
});

it.each(['absent', 'unreadable', 'write failure'])('never sends or recovers an unposted claim on %s', async fault => {
  const prefix = 'pos-cash-movement-queue:101:queue:';
  const read = localStorage.getItem.bind(localStorage);
  const write = localStorage.setItem.bind(localStorage);
  const get = vi.spyOn(localStorage, 'getItem').mockImplementation(name => {
    if (name.startsWith(prefix)) {
      if (fault === 'absent') return null;
      if (fault === 'unreadable') throw new Error('Access denied');
    }
    return read(name);
  });
  const put = vi.spyOn(localStorage, 'setItem').mockImplementation((name, text) => {
    if (name.startsWith(prefix) && fault === 'write failure') throw new Error('Full');
    write(name, text);
  });
  try {
    await expect(submit()).rejects.toThrow();
  } finally {
    get.mockRestore();
    put.mockRestore();
  }
  expect(send).not.toHaveBeenCalled();
  await cash.persist.rehydrate();
  cash.getState().requeueStalled();
  expect(cash.getState().latest()).toEqual([]);
  const stored = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i));
  expect(stored.filter(key => key?.startsWith(prefix))).toEqual([]);
  expect(drawer.getState().movements).toEqual([]);
});

it('keeps one original pending entry on a trusted offline drawer', async () => {
  vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));
  resolve.mockImplementation(resolveOpenSessionId);
  send.mockRejectedValue(new TypeError('Failed to fetch'));
  await expect(submit()).resolves.toMatchObject({ queued: true });
  expect(send).toHaveBeenCalledTimes(1);
  expect(cash.getState().latest()).toMatchObject([{ sessionId: 10, status: 'pending', payload: { amount: 4 } }]);
  expect(drawer.getState().movements).toHaveLength(1);
});

it('allows a verified locationless device and rechecks close claims after asynchronous preparation', async () => {
  useEmployeeSessionStore.setState({ employee: null, isActive: false });
  useTerminalContextStore.getState().clearTerminalContext();
  const owner = drawerOwner();
  if (owner?.kind !== 'device') throw new Error('Missing device');
  adoptDrawer({ ...owner, sessionId: 10 }, 100);
  const post = vi.fn(async () => true);
  await expect(withDrawerTrade(closeIdentity(), 10, resolve, post)).resolves.toBe(true);
  await expect(withDrawerTrade(closeIdentity(), 10, resolve, async ({ assertCurrent }) => {
    await Promise.resolve();
    closes.getState().enqueue({ sessionId: 10, closingFloat: 6 });
    assertCurrent();
    return post();
  })).rejects.toThrow();
  expect(post).toHaveBeenCalledTimes(1);
});

it('returns a localized failure on a stalled verification without a late reservation', async () => {
  vi.useFakeTimers();
  let release!: () => void;
  resolve.mockImplementationOnce(() => new Promise<number>(done => { release = () => done(10); }));
  const result = expect(submit()).rejects.toMatchObject({ statusCode: 409, key: 'closeSession.verifyDrawer' });
  await vi.advanceTimersByTimeAsync(61000);
  await result;
  release();
  await vi.advanceTimersByTimeAsync(1000);
  expect(send).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([]);
});

it('keeps a lost acknowledgment for the original tenant after a switch', async () => {
  vi.useFakeTimers();
  let release!: () => void;
  send.mockImplementationOnce(() => new Promise<void>(done => { release = done; }));
  const request = submit('swap');
  await vi.advanceTimersByTimeAsync(1000);
  const [claim] = cash.getState().latest();
  expect(claim.status).toBe('syncing');
  const key = 'pos-cash-movement-queue:101:queue:' + claim.id;
  expect(localStorage.getItem(key)).toBe(JSON.stringify(claim));
  openTradeDrawer(11, '9', 4, 'next-token', 202);
  await vi.advanceTimersByTimeAsync(61000);
  await expect(request).resolves.toMatchObject({ queued: true });
  expect(drawer.getState()).toMatchObject({ sessionId: 11, movements: [] });
  expect(localStorage.getItem('pos-cash-movement-queue:202:queue:' + claim.id)).toBeNull();
  expect(localStorage.getItem(key)).toBe(JSON.stringify(claim));
  openTradeDrawer();
  await cash.persist.rehydrate();
  await submitInCloseTurn(async () => {
    cash.getState().requeueStalled();
    await recoverCashReservations();
  });
  expect(cash.getState().latest()).toEqual([{ ...claim, status: 'pending' }]);
  release();
  await vi.advanceTimersByTimeAsync(1000);
  await submitInCloseTurn(async () => undefined);
  expect(cash.getState().latest()).toEqual([]);
  expect(send).toHaveBeenCalledTimes(1);
});
