import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { activeCloseScope } from '../close-session/closeIdentity';
import { adoptDrawer } from '../open-session/registerDiscovery';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { installFakeLocks, removeFakeLocks } from '../../test/fakeLocks';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { retryCashMovement, syncPendingCashMovements } from './cashMovementQueueSync';
import { processCashDrawerAction } from './cashDrawerWorkflow';
import { openTradeDrawer, resetTradeDrawer } from './tradeFixture';

const cash = useCashMovementQueueStore;
const payload = {
  branch_id: 1, terminal_id: 2, session_id: 10, employee_id: 3, amount: 6,
  client_entry_id: 'entry-1234', operator_token: 'signed.employee.token', reason: 'Safe',
};
const send = vi.fn<() => Promise<void>>();
const retry = vi.fn<() => Promise<void>>();
const drain = () => submitInCloseTurn(() => syncPendingCashMovements(retry));
const manual = (id: string) => submitInCloseTurn(() => retryCashMovement(id, retry));
const submit = () => processCashDrawerAction({
  action: 'drop', amountInput: '6', reason: 'Safe',
  drawer: { cashDrop: vi.fn(), paidIn: vi.fn(), paidOut: vi.fn(), openDrawer: vi.fn() },
  context: {
    branchId: 1, employeeId: 3, terminalId: 2, activeSessionId: 10,
    operatorToken: payload.operator_token, resolveSessionId: async () => 10,
  },
  enqueueMovement: cash.getState().enqueue,
  syncMovement: send,
});
const switchTenant = () => openTradeDrawer(11, '9', 4, 'new-token', 202);
const storageKeys = () => Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i) ?? '');
const rowPrefix = 'pos-cash-movement-queue:101:queue:';
let cashDenied = false;

beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  cashDenied = false;
  send.mockReset().mockResolvedValue(undefined);
  retry.mockReset().mockResolvedValue(undefined);
  vi.stubGlobal('fetch', async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.endsWith('/sessions/current'))
      return Response.json({ has_open_session: true, session: { id: '10', location_id: '1' } });
    if (url.endsWith('/10/cash'))
      return cashDenied ? Response.json({}, { status: 403 }) : Response.json({ cash: { currency: 'USD' } });
    return Response.json({});
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  resetTradeDrawer();
});

it('never automatically retries a refused first post after losing the fallback lease', async () => {
  removeFakeLocks();
  vi.useFakeTimers();
  try {
    send.mockImplementationOnce(async () => {
      localStorage.removeItem('pos-sending:101');
      throw Object.assign(new Error('Refused'), { statusCode: 422 });
    });
    const rejected = expect(submit()).rejects.toMatchObject({ statusCode: 422 });
    await vi.advanceTimersByTimeAsync(1000);
    await rejected;
  } finally {
    vi.useRealTimers();
    installFakeLocks();
  }
  const outcomes = storageKeys().filter(key => key.includes(':outcome:'));
  expect(outcomes).toHaveLength(1);
  expect(outcomes[0]).toMatch(/^pos-cash-movement-queue:101:outcome:/);
  expect(localStorage.getItem(outcomes[0])).not.toContain(payload.operator_token);
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([]);
  expect(localStorage.getItem(outcomes[0])).toBeNull();
});

it.each([403, 422, 200, 503])('holds a first attempt for review on returning after %s under a different business', async statusCode => {
  send.mockImplementationOnce(async () => {
    switchTenant();
    if (statusCode !== 200) throw Object.assign(new Error('Response'), { statusCode });
  });
  if (statusCode === 403 || statusCode === 422) await expect(submit()).rejects.toMatchObject({ statusCode });
  else await submit();
  expect(send).toHaveBeenCalledOnce();
  expect(storageKeys().filter(key => key.startsWith('pos-cash-movement-queue:202:queue:'))).toEqual([]);
  expect(storageKeys().filter(key => key.includes(':outcome:'))).toEqual([]);
  openTradeDrawer();
  await cash.persist.rehydrate();
  const [original] = cash.getState().latest();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([{ ...original, status: 'failed' }]);
});

it('holds an unposted reservation after failed readback and failed cleanup across restart', async () => {
  const write = localStorage.setItem.bind(localStorage);
  const read = localStorage.getItem.bind(localStorage);
  const remove = localStorage.removeItem.bind(localStorage);
  let blocked = false;
  const get = vi.spyOn(localStorage, 'getItem').mockImplementation(key => {
    if (blocked && key.startsWith(rowPrefix)) throw new Error('No read');
    return read(key);
  });
  const put = vi.spyOn(localStorage, 'setItem').mockImplementation((key, text) => {
    if (blocked) throw new Error('No write');
    write(key, text);
    if (key.startsWith(rowPrefix)) blocked = true;
  });
  const del = vi.spyOn(localStorage, 'removeItem').mockImplementation(key => {
    if (blocked) throw new Error('No cleanup');
    remove(key);
  });
  try {
    await expect(submit()).rejects.toThrow();
  } finally {
    get.mockRestore();
    put.mockRestore();
    del.mockRestore();
  }
  expect(send).not.toHaveBeenCalled();
  const stale = storageKeys().find(key => key.startsWith(rowPrefix));
  if (!stale) throw new Error('Missing unposted record');
  switchTenant();
  cash.setState({ queue: [] });
  openTradeDrawer();
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toMatchObject([{ status: 'failed', payload: { amount: 6 } }]);
});

it('preserves an edited row even with the same id when a stale outcome arrives', async () => {
  send.mockImplementationOnce(async () => {
    switchTenant();
    throw Object.assign(new Error('Refused'), { statusCode: 403 });
  });
  await expect(submit()).rejects.toThrow();
  const [claim] = cash.getState().queue;
  const replacement = { ...claim, payload: { ...claim.payload, amount: 44 } };
  localStorage.setItem(rowPrefix + claim.id, JSON.stringify(replacement));
  openTradeDrawer();
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toMatchObject([{ id: claim.id, payload: { amount: 44 } }]);
});

it('holds a crash until a verified operator explicitly sends the exact original', async () => {
  const entry = cash.getState().enqueue({ action: 'drop', payload, reserve: true });
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().queue).toMatchObject([{ id: entry.id, status: 'failed' }]);
  openTradeDrawer(10, '8');
  expect(await manual(entry.id)).toBe(false);
  openTradeDrawer();
  useEmployeeSessionStore.setState(({ employee }) => ({ employee: employee && { ...employee, posUserId: '72' } }));
  const newOperator = activeCloseScope();
  if (!newOperator) throw new Error('Missing operator');
  adoptDrawer(newOperator, 100);
  expect(await manual(entry.id)).toBe(false);
  openTradeDrawer(10, '3', 1, 'signed.employee.token', 101, 2);
  expect(await manual(entry.id)).toBe(false);
  openTradeDrawer();
  cashDenied = true;
  expect(await manual(entry.id)).toBe(false);
  expect(retry).not.toHaveBeenCalled();
  cashDenied = false;
  expect(await manual(entry.id)).toBe(true);
  expect(retry).toHaveBeenCalledExactlyOnceWith('drop', payload, '101');
  expect(cash.getState().latest()).toEqual([]);
});

async function pendingPost(switchDuring = false) {
  vi.useFakeTimers();
  let answer!: (code: number) => void;
  send.mockImplementationOnce(() => new Promise<void>((resolve, reject) => {
    answer = code => code === 200 ? resolve() : reject(Object.assign(new Error('Response'), { statusCode: code }));
  }));
  const request = submit();
  await vi.advanceTimersByTimeAsync(1000);
  const [original] = cash.getState().latest();
  if (switchDuring) switchTenant();
  await vi.advanceTimersByTimeAsync(60000);
  await expect(request).resolves.toMatchObject({ queued: true });
  return {
    original,
    async respond(code: number) {
      answer(code);
      await vi.advanceTimersByTimeAsync(0);
      await submitInCloseTurn(async () => undefined);
    },
  };
}

it('retains an unanswered post for explicit review through reload until the actual response arrives', async () => {
  const { respond, original } = await pendingPost();
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([{ ...original, status: 'failed' }]);
  await respond(503);
  await drain();
  expect(retry).toHaveBeenCalledExactlyOnceWith('drop', original.payload, '101');
  expect(cash.getState().latest()).toEqual([]);
});

it.each([403, 422, 200, 503])('settles a late %s at 61 seconds before automatic recovery', async code => {
  const { respond, original } = await pendingPost();
  await respond(code);
  await cash.persist.rehydrate();
  await drain();
  expect(retry).toHaveBeenCalledTimes(code === 503 ? 1 : 0);
  if (code === 403 || code === 422) {
    expect(cash.getState().latest()).toEqual([{ ...original, status: 'failed' }]);
  } else {
    expect(cash.getState().latest()).toEqual([]);
  }
});

it.each([false, true])('keeps a late denial with the initial business after switching before timeout %s', async before => {
  const { respond, original } = await pendingPost(before);
  if (!before) switchTenant();
  await respond(403);
  expect(storageKeys().filter(key => key.includes(':outcome:'))).toEqual([]);
  expect(storageKeys().filter(key => key.startsWith('pos-cash-movement-queue:202:'))).toEqual([]);
  openTradeDrawer();
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([{ ...original, status: 'failed' }]);
});

it.each([200, 422])('keeps a later retry intact when the first request returns %s', async code => {
  const { respond, original } = await pendingPost();
  cash.getState().retry(original.id);
  const replacement = structuredClone(cash.getState().latest());
  await respond(code);
  expect(cash.getState().latest()).toEqual(replacement);
  expect(replacement).toMatchObject([{ status: 'syncing', retries: 2 }]);
});

it('keeps a replacement payload with the same pending id and retry count', async () => {
  const { respond, original } = await pendingPost();
  const [pending] = cash.getState().latest();
  const replacement = { ...pending, payload: { ...pending.payload, amount: 48 } };
  localStorage.setItem(rowPrefix + original.id, JSON.stringify(replacement));
  await respond(200);
  expect(cash.getState().latest()).toEqual([replacement]);
});

it('holds an exact late refusal even if the original tab cannot store a separate outcome', async () => {
  const { respond, original } = await pendingPost();
  const write = localStorage.setItem.bind(localStorage);
  const put = vi.spyOn(localStorage, 'setItem').mockImplementation((key, text) => {
    if (key.includes(':outcome:')) throw new Error('Storage full');
    write(key, text);
  });
  try {
    await respond(403);
  } finally {
    put.mockRestore();
  }
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([{ ...original, status: 'failed' }]);
});

it('holds an unresolved post when storage becomes unreadable at the timeout', async () => {
  vi.useFakeTimers();
  send.mockImplementationOnce(() => new Promise(() => undefined));
  const request = submit();
  await vi.advanceTimersByTimeAsync(1000);
  const [claim] = cash.getState().latest();
  const read = localStorage.getItem.bind(localStorage);
  const denied = vi.spyOn(localStorage, 'getItem').mockImplementation(key => {
    if (key.startsWith(rowPrefix)) throw new Error('Read denied');
    return read(key);
  });
  try {
    const result = expect(request).resolves.toMatchObject({ queued: true });
    await vi.advanceTimersByTimeAsync(60000);
    await result;
  } finally {
    denied.mockRestore();
  }
  await cash.persist.rehydrate();
  await drain();
  expect(retry).not.toHaveBeenCalled();
  expect(cash.getState().latest()).toEqual([{ ...claim, status: 'failed' }]);
});
