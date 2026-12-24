import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER } from '@voxire/api';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { installFakeLocks, removeFakeLocks } from '../../test/fakeLocks';
import { closeAllTabs, leaveRoom, shareStorageBetweenTabs } from '../../test/__tests__/browserStorage';
import type { SharedLists } from '../../shared/services/storage/acrossTabs';
import type { QueuedCashMovement } from '../../shared/stores/cashMovementQueueStore';

// Capture the browser methods before the shared-storage spies wrap them.
const store = localStorage.setItem.bind(localStorage);
const remove = localStorage.removeItem.bind(localStorage);
const proof = { movementId: '57', currency: 'KWD', evidence: 'Shift slip 731' };
const payload = {
  branch_id: 4,
  session_id: 30,
  terminal_id: 3,
  employee_id: 7,
  amount: 1.257,
  reason: 'Deposit',
};
async function openTab(businessId = '101') {
  vi.resetModules();
  const { useCashMovementQueueStore: cash } = await import('../../shared/stores/cashMovementQueueStore');
  const { useEmployeeSessionStore: staff } = await import('../../shared/stores/employeeSessionStore');
  const { useUserStore } = await import('../../shared/stores/userStore');
  const { useTerminalContextStore } = await import('../../shared/stores/terminalContextStore');
  const { useRegisterSessionStore } = await import('../../shared/stores/registerSessionStore');
  const { hydratePosBusinessStores } = await import('../../shared/services/storage/tenantHydration');
  const { linkLegacyCashMovement: link } = await import('./legacyCashLink');
  await hydratePosBusinessStores(businessId);
  const { useOfflineQueueStore } = await import('../../shared/stores/offlineQueueStore');
  useOfflineQueueStore.setState({ online: true });
  useUserStore.setState({
    isAuthenticated: true,
    userId: '5',
    businessId,
  });
  function signIn(token: string, id = '9', locationId = 4, role = 'manager') {
    staff.setState({
      isActive: true,
      employee: {
        id,
        posUserId: '19',
        locationId,
        name: 'Supervisor',
        role,
        operatorToken: token,
        operatorTokenExpiresAt: new Date(Date.now() + 3600000).toISOString(),
        capabilities: {
          canVoid: false,
          canRefund: false,
          canOpenDrawer: false,
          canApplyDiscount: false,
          maxDiscountPct: 0,
        },
      },
    });
  }
  const openSession = (id: number) =>
    useRegisterSessionStore.getState().setActiveSession({ id, openingFloat: 100 });
  useTerminalContextStore.getState().setTerminalContext(4, 3, businessId);
  openSession(30);
  signIn('synthetic-token');
  const latest = () => cash.getState().latest()[0];
  function restore(status: QueuedCashMovement['status'], operator_token?: string) {
    const entry: QueuedCashMovement = {
      id: 'cm_a2e31dr5',
      businessId,
      locationId: 4,
      sessionId: 30,
      userId: '7',
      action: 'drop',
      payload: { ...payload, operator_token },
      queuedAt: '2026-12-09T00:00:00.000Z',
      retries: status === 'syncing' ? 1 : 0,
      status,
      ...(status === 'failed' ? { lastError: 'Failed to fetch' } : {}),
    };
    cash.setState(({ queue }) => ({ queue: [...queue, entry] }));
    return latest();
  }
  const fail = (token?: string) => restore('failed', token);
  return { link, cash, fail, latest, signIn, restore, openSession };
}

async function olderDiscard(id: string) {
  const { shareAcrossTabs } = await import('../../shared/services/storage/acrossTabs');
  const { posBusinessStorage } = await import('../../shared/services/storage/posTenantStorage');
  const { createStore } = await import('zustand/vanilla');
  const { persist } = await import('zustand/middleware');
  const name = 'pos-cash-movement-queue';
  const tabs: SharedLists = shareAcrossTabs(posBusinessStorage, name, ['queue'], () => older);
  const older = createStore<{ queue: QueuedCashMovement[] }>()(
    persist((): { queue: QueuedCashMovement[] } => ({ queue: [] }), {
      name,
      storage: tabs.storage,
      skipHydration: true,
    })
  );
  await older.persist.rehydrate();
  return () => {
    tabs.readLatest();
    older.setState(({ queue }) => ({
      queue: queue.filter((entry) => entry.id !== id),
    }));
  };
}

function reply(entry: QueuedCashMovement, status = 200) {
  return new Response(JSON.stringify({ queue_id: entry.id, movement_id: '57' }), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

beforeEach(() => {
  localStorage.clear();
  clearTestBusinessToken();
  setTestBusinessToken(101, 5);
  installFakeLocks();
  shareStorageBetweenTabs();
  vi.spyOn(globalThis, 'fetch').mockRejectedValue(new Error('Failed to fetch'));
});
afterEach(() => {
  closeAllTabs();
  vi.useRealTimers();
  removeFakeLocks();
  vi.restoreAllMocks();
  clearTestBusinessToken();
});

it('persists evidence before POST and reuses exactly that link after a lost answer and restart', async () => {
  const a = await openTab();
  const entry = a.fail();
  const stored = () => localStorage.getItem('pos-cash-movement-queue:101:recovery:' + entry.id);
  let before: string | null = null;
  vi.mocked(fetch).mockImplementationOnce(async () => {
    before = stored();
    throw new Error('Failed to fetch');
  });
  expect(await a.link(entry, proof)).toBe('uncertain');
  expect(before).toContain(proof.evidence);
  expect(before).not.toContain('synthetic-token');
  expect(localStorage.getItem('pos-cash-movement-queue:101')).not.toContain(proof.evidence);
  expect(localStorage.getItem('pos-cash-movement-queue:101:queue:' + entry.id)).not.toContain(proof.evidence);
  const b = await openTab();
  expect(b.latest().legacyLink?.request.movementId).toBe('57');
  b.signIn('other', '8');
  expect(await b.link(b.latest())).toBe('invalid');
  b.signIn('renewed');
  expect(await b.link(b.latest(), { ...proof, movementId: '58' })).toBe('invalid');
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry, 403));
  expect(await b.link(b.latest())).toBe('uncertain');
  expect(stored()).toBe(before);
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await b.link(b.latest())).toBe('linked');
  expect(fetch).toHaveBeenCalledTimes(3);
  for (const [index, [url, init]] of vi.mocked(fetch).mock.calls.entries()) {
    expect(String(url)).toMatch(/\/pos\/cash\/v1\/legacy-links$/);
    expect(init?.method).toBe('POST');
    expect(new Headers(init?.headers).get(BUSINESS_ID_HEADER)).toBe('101');
    expect(JSON.parse(String(init?.body))).toEqual({
      queue_id: entry.id,
      movement_id: '57',
      business_id: '101',
      branch_id: '4',
      session_id: '30',
      terminal_id: '3',
      type: 'drop',
      amount: '1.257',
      reason: 'Deposit',
      currency: 'KWD',
      evidence: proof.evidence,
      operator_token: index === 0 ? 'synthetic-token' : 'renewed',
    });
  }
  expect(a.latest()).toBeUndefined();
  expect((await openTab()).latest()).toBeUndefined();
});

it('keeps the row on invalid proof, conflicting provenance, stale selection or wrong identity', async () => {
  const a = await openTab();
  const entry = a.fail();
  for (const change of [
    { userId: '8' },
    { locationId: 1 },
    { sessionId: 31 },
    { businessId: '2' },
    { payload: { ...payload, client_entry_id: 'key' } },
    { payload: { ...payload, amount: 1.0001 } },
    { payload: { ...payload, currency: 'USD' } },
    { payload: { ...payload, terminal_id: null } },
    { payload: { ...payload, reason: null } },
  ]) {
    expect(await a.link({ ...entry, ...change }, proof)).toBe('invalid');
  }
  expect(await a.link({ ...entry, action: 'swap' }, proof)).toBe('invalid');
  expect(await a.link(entry, { ...proof, evidence: ' ' })).toBe('invalid');
  expect(await a.link(entry, { ...proof, movementId: '1.2' })).toBe('invalid');
  a.signIn('other', '9', 5);
  expect(await a.link(entry, proof)).toBe('invalid');
  a.signIn('restored');
  setTestBusinessToken(101, 6);
  expect(await a.link(entry, proof)).toBe('invalid');
  setTestBusinessToken(101, 5);
  a.cash.getState().markFailed(entry.id, 'Replacement');
  expect(await a.link(entry, proof)).toBe('stale');
  expect(fetch).not.toHaveBeenCalled();
});

it('never transmits an unstored draft', async () => {
  const a = await openTab();
  const entry = a.fail();
  leaveRoom(0);
  expect(await a.link(entry, proof)).toBe('storage');
  expect(fetch).not.toHaveBeenCalled();
  expect(a.latest()?.id).toBe(entry.id);
});

it('keeps the draft on a wrong acknowledgment or a changed operator', async () => {
  const a = await openTab();
  const entry = a.fail();
  vi.mocked(fetch).mockResolvedValueOnce(reply({ ...entry, id: 'cm_other' }));
  expect(await a.link(entry, proof)).toBe('uncertain');
  vi.mocked(fetch).mockImplementationOnce(async () => {
    a.signIn('other', '10');
    return reply(entry);
  });
  expect(await a.link(a.latest())).toBe('stale');
  expect(a.latest().legacyLink).toBeDefined();
});

it('permits correction only on a definitive first refusal under an exclusive browser turn', async () => {
  const a = await openTab();
  const entry = a.fail();
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry, 403));
  expect(await a.link(entry, proof)).toBe('denied');
  expect(a.latest().legacyLink).toBeUndefined();
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await a.link(a.latest(), proof)).toBe('linked');
});

it('serializes competing tabs and cannot apply an old selection to a new draft', async () => {
  const a = await openTab();
  const entry = a.fail();
  const b = await openTab();
  const selected = b.latest();
  const outcome = await Promise.all([a.link(entry, proof), b.link(selected, { ...proof, movementId: '58' })]);
  expect(outcome).toEqual(['uncertain', 'stale']);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(b.latest().legacyLink?.request.movementId).toBe('57');
});

it.each(['pending', 'syncing'] as const)('holds a restored %s posting until manager proof', async (status) => {
  const a = await openTab();
  const original = a.restore(status);
  const b = await openTab();
  const { useSessionCloseQueueStore: closes } = await import('../../shared/stores/sessionCloseQueueStore');
  const { sendOneClose, sendWaiting, sendOneEntry } = await import('./sendQueues');
  const { countWaiting, countUnsent, unresolvedLegacyCash } = await import('./sessionQueue');
  const close = closes.getState().enqueue({ sessionId: 30, expected: 100, closingFloat: 100, variance: 0 });
  expect(b.latest().status).toBe(status);
  expect(countWaiting(30)).toBe(1);
  expect(unresolvedLegacyCash(30)).toBe(1);
  expect(await sendOneClose(close.id, true)).toEqual({ sent: false, left: 0 });
  await sendWaiting();
  expect(await sendOneEntry(original.id)).toBe(false);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(fetch).toHaveBeenCalledWith(expect.stringMatching(/\/sessions\/current$/), expect.objectContaining({ method: 'GET' }));
  expect(b.latest()).toMatchObject({ status: 'failed', retries: status === 'pending' ? 0 : 1 });
  expect(countWaiting(30)).toBe(1);
  expect(countUnsent(30)).toBe(1);
  expect(countWaiting(31)).toBe(0);
  vi.mocked(fetch).mockResolvedValueOnce(reply(original));
  expect(await b.link(b.latest(), proof)).toBe('linked');
  expect(countWaiting(30)).toBe(0);
});

it('holds only the affected queued close even when explicitly retried', async () => {
  const a = await openTab();
  const entry = a.fail();
  const { useSessionCloseQueueStore: closes } = await import('../../shared/stores/sessionCloseQueueStore');
  const { sendOneClose } = await import('./sendQueues');
  const { countWaiting, countUnsent } = await import('./sessionQueue');
  const close = closes.getState().enqueue({ sessionId: 30, expected: 100, closingFloat: 100, variance: 0 });
  expect(countWaiting(30)).toBe(1);
  expect(countWaiting(31)).toBe(0);
  expect(countUnsent(30)).toBe(1);
  expect(await sendOneClose(close.id, true)).toEqual({ sent: false, left: 0 });
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(fetch).toHaveBeenCalledWith(expect.stringMatching(/\/sessions\/current$/), expect.objectContaining({ method: 'GET' }));
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await a.link(entry, proof)).toBe('linked');
  expect(countWaiting(30)).toBe(0);
});

it('does not forget a confirmed link when the completion cannot be stored', async () => {
  const a = await openTab();
  const entry = a.fail();
  vi.mocked(fetch).mockImplementationOnce(async () => {
    leaveRoom(0);
    return reply(entry);
  });
  expect(await a.link(entry, proof)).toBe('storage');
  expect(a.latest().legacyLink?.request.movementId).toBe('57');
  leaveRoom(10000);
  const b = await openTab();
  b.signIn('fresh');
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await b.link(b.latest())).toBe('linked');
});

it('keeps failed legacy items out of automatic sends and blocks only their own session', async () => {
  const a = await openTab();
  a.fail();
  const { useSessionCloseQueueStore: closes } = await import('../../shared/stores/sessionCloseQueueStore');
  const { syncPendingSessionCloses } = await import('../close-session/sessionCloseQueueSync');
  const { syncPendingCashMovements } = await import('../cash-drop/cashMovementQueueSync');
  for (const sessionId of [30, 31]) {
    a.openSession(sessionId);
    closes.getState().enqueue({ sessionId, expected: 100, closingFloat: 100, variance: 0 });
  }
  const send = vi.fn(async () => undefined);
  await syncPendingCashMovements(send);
  expect(send).not.toHaveBeenCalled();
  await syncPendingSessionCloses(send);
  expect(send.mock.calls).toMatchObject([[{ sessionId: 31 }, '101', { sessionId: 31 }]]);
  setTestBusinessToken(202, 5);
  const { countWaiting } = await import('./sessionQueue');
  expect(countWaiting(30)).toBe(0);
});

it('allows a cashier title only with live review and link approval', async () => {
  const a = await openTab();
  const entry = a.fail();
  const { reviewLegacyCash } = await import('./legacyCashLink');
  a.signIn('cashier-token', '9', 4, 'cashier');
  vi.mocked(fetch).mockResolvedValueOnce(Response.json(grant)).mockResolvedValueOnce(reply(entry));
  expect((await reviewLegacyCash(entry))?.valid()).toBe(true);
  expect(await a.link(entry, proof)).toBe('linked');
  expect(a.latest()).toBeUndefined();
  expect(fetch).toHaveBeenCalledTimes(2);
});

it('keeps a protected link private after another authorized manager signs in', async () => {
  const a = await openTab();
  const entry = a.fail();
  expect(await a.link(entry, proof)).toBe('uncertain');
  const { reviewLegacyCash } = await import('./legacyCashLink');
  a.signIn('other', '11');
  expect(await reviewLegacyCash(a.latest())).toBeNull();
  expect(a.latest().legacyLink?.request.evidence).toBe(proof.evidence);
  expect(fetch).toHaveBeenCalledTimes(1);
});

it('never starts a new link without a browser lock', async () => {
  removeFakeLocks();
  const a = await openTab();
  const entry = a.fail();
  expect(await a.link(entry, proof)).toBe('unavailable');
  expect(a.latest().legacyLink).toBeUndefined();
  expect(fetch).not.toHaveBeenCalled();
});

it('releases a denied first attempt after an operator switch without changing the cash entry', async () => {
  const a = await openTab();
  const entry = a.fail();
  vi.mocked(fetch).mockImplementationOnce(async () => {
    a.signIn('replacement', '11');
    return reply(entry, 403);
  });
  expect(await a.link(entry, proof)).toBe('denied');
  expect(a.latest().legacyLink).toBeUndefined();
  const b = await openTab();
  b.signIn('renewed', '11');
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await b.link(b.latest(), proof)).toBe('linked');
});

it('cleans up stored evidence and keeps other cash and drawer totals', async () => {
  const a = await openTab();
  const entry = a.fail();
  const { useCashDrawerStore: drawer } = await import('../../shared/stores/cashDrawerStore');
  drawer.getState().openDrawer(100);
  drawer.getState().cashDrop(payload.amount, payload.reason);
  const expected = drawer.getState().expectedCash();
  const movements = drawer.getState().movements;
  const b = await openTab();
  const other = b.cash.getState().enqueue({ action: 'paid_in', payload: { ...payload, client_entry_id: 'other' } });
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await a.link(entry, proof)).toBe('linked');
  const compatibility = localStorage.getItem('pos-cash-movement-queue:101');
  expect(compatibility).not.toContain(proof.evidence);
  expect(compatibility).toContain(other.id);
  expect(localStorage.getItem('pos-cash-movement-queue:101:queue:' + entry.id)).toBeNull();
  expect((await openTab()).cash.getState().queue).toEqual([other]);
  expect(drawer.getState().movements).toEqual(movements);
  expect(drawer.getState().expectedCash()).toBe(expected);
});

it('removes cash stored only in the compatibility list when individual row writes fail', async () => {
  const a = await openTab();
  const rowKey = 'pos-cash-movement-queue:101:queue:';
  const failure = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (key.startsWith(rowKey)) throw new DOMException('Full', 'QuotaExceededError');
    store(key, value);
  });
  const entry = a.fail();
  expect(localStorage.getItem(rowKey + entry.id)).toBeNull();
  expect(localStorage.getItem('pos-cash-movement-queue:101')).toContain(entry.id);
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await a.link(entry, proof)).toBe('linked');
  failure.mockRestore();
  expect(localStorage.getItem('pos-cash-movement-queue:101')).not.toContain(entry.id);
  expect((await openTab()).latest()).toBeUndefined();
});

it.each(['during send', 'after timeout'])('preserves one link when an older tab discards it %s', async (when) => {
  const a = await openTab();
  const entry = a.fail('former-cashier-token');
  const { useCashDrawerStore: drawer } = await import('../../shared/stores/cashDrawerStore');
  drawer.getState().openDrawer(100);
  drawer.getState().cashDrop(payload.amount, payload.reason);
  const expected = drawer.getState().expectedCash();
  const movements = drawer.getState().movements;
  const discard = await olderDiscard(entry.id);
  const other = await openTab();
  const recovery = () => localStorage.getItem('pos-cash-movement-queue:101:recovery:' + entry.id);
  let before: string | null = null;
  vi.useFakeTimers();
  vi.mocked(fetch).mockImplementationOnce(() => {
    before = recovery();
    if (when === 'during send') discard();
    return new Promise<Response>(() => {});
  });
  const attempt = a.link(entry, proof);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(await attempt).toBe('uncertain');
  await vi.advanceTimersByTimeAsync(500);
  vi.useRealTimers();
  if (when === 'after timeout') discard();
  await Promise.resolve();
  expect(localStorage.getItem('pos-cash-movement-queue:101:finished')).toContain('queue:' + entry.id);
  expect(localStorage.getItem('pos-cash-movement-queue:101:queue:' + entry.id)).toBeNull();
  expect(other.cash.getState().queue).toMatchObject([
    { id: entry.id, status: 'failed', legacyLink: { request: proof } },
  ]);
  expect(before).toContain(proof.evidence);
  expect(before).not.toContain('synthetic-token');
  expect(before).not.toContain('former-cashier-token');
  expect(recovery()).toBe(before);
  const stale = other.latest();
  other.cash.getState().retry(entry.id);
  other.cash.getState().markFailed(entry.id, 'Replacement');
  expect(other.cash.getState().queue).toEqual([stale]);
  closeAllTabs();
  setTestBusinessToken(202, 5);
  const foreign = await openTab('202');
  expect(foreign.cash.getState().queue).toEqual([]);
  expect(await foreign.link(stale)).toBe('invalid');
  setTestBusinessToken(101, 5);
  const b = await openTab();
  expect(b.cash.getState().queue).toEqual([stale]);
  const { countWaiting, countUnsent } = await import('./sessionQueue');
  expect(countWaiting(30)).toBe(1);
  expect(countUnsent(30)).toBe(1);
  expect(countWaiting(31)).toBe(0);
  b.signIn('wrong-manager', '8');
  expect(await b.link(b.latest())).toBe('invalid');
  b.signIn('renewed');
  expect(await b.link(b.latest(), { ...proof, movementId: '58' })).toBe('invalid');
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await b.link(b.latest())).toBe('linked');
  expect(countWaiting(30)).toBe(0);
  other.cash.getState().enqueue({
    action: 'paid_in',
    payload: { ...payload, client_entry_id: 'other' },
  });
  expect(await other.link(stale)).toBe('stale');
  expect(recovery()).toBeNull();
  expect((await openTab()).cash.getState().queue.map((item) => item.id)).not.toContain(entry.id);
  expect(drawer.getState().movements).toEqual(movements);
  expect(drawer.getState().expectedCash()).toBe(expected);
  expect(fetch).toHaveBeenCalledTimes(2);
  const bodies = vi.mocked(fetch).mock.calls.map(([, init]) => JSON.parse(String(init?.body)));
  expect(bodies[1]).toEqual({ ...bodies[0], operator_token: 'renewed' });
});

it('keeps the failed cash without refused proof even when the original was discarded', async () => {
  const a = await openTab();
  const entry = a.fail();
  const discard = await olderDiscard(entry.id);
  vi.mocked(fetch).mockImplementationOnce(async () => {
    discard();
    return reply(entry, 409);
  });
  expect(await a.link(entry, proof)).toBe('conflict');
  const b = await openTab();
  expect(b.cash.getState().queue).toEqual([entry]);
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await b.link(b.latest(), { ...proof, evidence: 'Verified receipt' })).toBe('linked');
  expect(a.latest()).toBeUndefined();
});

it('stops before posting if only the recovery key exceeds the quota', async () => {
  const a = await openTab();
  const entry = a.fail();
  const failure = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (key.endsWith(':recovery:' + entry.id)) throw new DOMException('Full', 'QuotaExceededError');
    store(key, value);
  });
  expect(await a.link(entry, proof)).toBe('storage');
  expect(fetch).not.toHaveBeenCalled();
  failure.mockRestore();
  expect((await openTab()).cash.getState().queue).toEqual([entry]);
});

it.each(['queue', 'recovery'])('keeps the proof until cleanup of the %s row succeeds', async (row) => {
  const a = await openTab();
  const entry = a.fail();
  expect(localStorage.getItem('pos-cash-movement-queue:101:queue:' + entry.id)).toContain(entry.id);
  const failure = vi.spyOn(localStorage, 'removeItem').mockImplementation((key) => {
    if (key.endsWith(':' + row + ':' + entry.id)) throw new DOMException('Unavailable', 'SecurityError');
    remove(key);
  });
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await a.link(entry, proof)).toBe('storage');
  expect(a.latest().legacyLink?.request.evidence).toBe(proof.evidence);
  failure.mockRestore();
  const b = await openTab();
  expect(b.cash.getState().queue).toHaveLength(1);
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await b.link(b.latest())).toBe('linked');
  expect((await openTab()).cash.getState().queue).toEqual([]);
});

it.each([{ amount: 3 }, { client_entry_id: 'replacement' }])(
  'preserves a replacement with the same queue id and changed payload %j',
  async (change) => {
    const a = await openTab();
    const entry = a.fail();
    const key = 'pos-cash-movement-queue:101:queue:' + entry.id;
    const replacement = { ...entry, sessionId: 31, payload: { ...entry.payload, ...change, session_id: 31 } };
    vi.mocked(fetch).mockImplementationOnce(async () => {
      localStorage.setItem(key, JSON.stringify(replacement));
      return reply(entry);
    });
    expect(await a.link(entry, proof)).toBe('stale');
    const b = await openTab();
    expect(b.latest().legacyLink?.request.evidence).toBe(proof.evidence);
    expect(await b.link(b.latest())).toBe('stale');
    const { countWaiting, countUnsent, unresolvedLegacyCash } = await import('./sessionQueue');
    for (const id of [30, 31]) {
      expect(unresolvedLegacyCash(id)).toBe(1);
      expect(countWaiting(id)).toBe(1);
      expect(countUnsent(id)).toBe(1);
    }
    expect(countWaiting(32)).toBe(0);
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(localStorage.getItem(key)).toBe(JSON.stringify(replacement));
    expect(localStorage.getItem('pos-cash-movement-queue:101:finished') ?? '').not.toContain(entry.id);
    const { stagedCashBlocksClose } = await import('../../shared/stores/cashMovementQueueStore');
    const { withPersistenceSuppressed } = await import('../../shared/services/storage/posTenantStorage');
    withPersistenceSuppressed(() => b.cash.setState({ queue: [] }));
    expect(stagedCashBlocksClose('101', 30)).toBe(true);
    expect(stagedCashBlocksClose('101', 31)).toBe(true);
    expect(stagedCashBlocksClose('101', 32)).toBe(false);
  }
);

it('accepts the original transaction despite updated delivery metadata and an old cashier token', async () => {
  const a = await openTab();
  const entry = a.fail('former-cashier-token');
  vi.mocked(fetch).mockImplementationOnce(async () => {
    localStorage.setItem(
      'pos-cash-movement-queue:101:queue:' + entry.id,
      JSON.stringify({ ...entry, retries: 7, lastError: 'Another failure' })
    );
    return reply(entry);
  });
  expect(await a.link(entry, proof)).toBe('linked');
  expect((await openTab()).cash.getState().queue).toEqual([]);
});

it('never retries or removes a movement without an entry key even with a modern queue id', async () => {
  const a = await openTab();
  const entry = a.cash.getState().enqueue({ action: 'drop', payload });
  const { sendOneEntry } = await import('./sendQueues');
  expect(await sendOneEntry(entry.id)).toBe(false);
  a.cash.getState().retry(entry.id);
  a.cash.getState().markSynced(entry.id);
  expect(await a.link(a.latest(), proof)).toBe('invalid');
  expect(fetch).not.toHaveBeenCalled();
  expect((await openTab()).latest()).toEqual({ ...entry, status: 'failed' });
});

it('checks the independent recovery row before closing even when ordinary storage has been cleared', async () => {
  const a = await openTab();
  const entry = a.fail();
  const discard = await olderDiscard(entry.id);
  expect(await a.link(entry, proof)).toBe('uncertain');
  discard();
  const { stagedCashBlocksClose } = await import('../../shared/stores/cashMovementQueueStore');
  const key = 'pos-cash-movement-queue:101:recovery:' + entry.id;
  const text = localStorage.getItem(key);
  expect(text).toContain(proof.evidence);
  a.cash.setState({ queue: [] });
  expect(stagedCashBlocksClose('101', 30)).toBe(true);
  expect(stagedCashBlocksClose('101', 31)).toBe(false);
  const get = localStorage.getItem.bind(localStorage);
  const unavailable = vi.spyOn(localStorage, 'getItem').mockImplementation((name) => {
    if (name === key) throw new DOMException('Unavailable', 'SecurityError');
    return get(name);
  });
  expect(stagedCashBlocksClose('101', 30)).toBe(true);
  unavailable.mockRestore();
});

const grant = {
  business_id: '101', branch_id: '4', terminal_id: '3', session_id: '30',
  device_user_id: '5', manager_user_id: '9', manager_pos_user_id: '19',
};

it.each(Object.keys(grant))('requires the exact %s before disclosing a held movement', async field => {
  const a = await openTab();
  const { reviewLegacyCash } = await import('./legacyCashLink');
  const entry = a.fail();
  vi.mocked(fetch).mockResolvedValueOnce(Response.json({ ...grant, [field]: '222' }));
  expect(await reviewLegacyCash(entry)).toBeNull();
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(a.latest()).toEqual(entry);
});

it('reviews a restored movement with the current manager and never sends the cash', async () => {
  const a = await openTab();
  const { reviewLegacyCash } = await import('./legacyCashLink');
  const entry = a.restore('syncing', 'old-token');
  vi.mocked(fetch).mockResolvedValueOnce(Response.json(grant));
  const review = await reviewLegacyCash(entry);
  expect(review?.entry).toEqual({ ...entry, status: 'failed' });
  expect(review?.valid()).toBe(true);
  expect(fetch).toHaveBeenCalledTimes(1);
  const [[url, options]] = vi.mocked(fetch).mock.calls;
  expect(String(url)).toMatch(/\/pos\/cash\/v1\/legacy-links\/review$/);
  expect(new Headers(options?.headers).get(BUSINESS_ID_HEADER)).toBe('101');
  expect(JSON.parse(String(options?.body))).toEqual({
    business_id: '101', session_id: '30', branch_id: '4', terminal_id: '3', operator_token: 'synthetic-token',
  });
  a.signIn('fresh');
  expect(review?.valid()).toBe(false);
});

it('withdraws a late grant after a terminal change and never requests one from a foreign terminal', async () => {
  const a = await openTab();
  const { reviewLegacyCash } = await import('./legacyCashLink');
  const { useTerminalContextStore } = await import('../../shared/stores/terminalContextStore');
  const entry = a.fail();
  vi.mocked(fetch).mockImplementationOnce(async () => {
    useTerminalContextStore.getState().setTerminalContext(4, 8, '101');
    return Response.json(grant);
  });
  expect(await reviewLegacyCash(entry)).toBeNull();
  expect(await reviewLegacyCash(entry)).toBeNull();
  expect(fetch).toHaveBeenCalledTimes(1);
});

async function savedLinkAtReplacementTill() {
  const a = await openTab();
  expect(await a.link(a.fail(), proof)).toBe('uncertain');
  const saved = a.latest();
  const { useTerminalContextStore: till } = await import('../../shared/stores/terminalContextStore');
  till.getState().setTerminalContext(4, 8, '101');
  const { confirmSavedCashLink, reviewLegacyCash } = await import('./legacyCashLink');
  const acknowledgment = { queue_id: saved.id, movement_id: '57', duplicate: true };
  return { ...a, saved, till, confirmSavedCashLink, reviewLegacyCash, acknowledgment };
}

it('checks the saved link from a replacement till without reopening or repeating the original movement', async () => {
  const a = await savedLinkAtReplacementTill();
  expect(await a.reviewLegacyCash(a.saved)).toBeNull();
  expect(await a.link(a.saved)).toBe('invalid');
  expect(fetch).toHaveBeenCalledTimes(1);
  vi.mocked(fetch).mockResolvedValueOnce(Response.json(a.acknowledgment));
  expect(await a.confirmSavedCashLink(a.saved)).toBe(true);
  expect(a.latest()).toBeUndefined();
  expect(fetch).toHaveBeenCalledTimes(2);
  const [[, link], [url, confirm]] = vi.mocked(fetch).mock.calls;
  expect(String(url)).toMatch(/\/pos\/cash\/v1\/legacy-links\/confirm$/);
  expect(confirm?.method).toBe('POST');
  expect(new Headers(confirm?.headers).get(BUSINESS_ID_HEADER)).toBe('101');
  expect(confirm?.body).toBe(link?.body);
  expect(JSON.parse(String(confirm?.body)).terminal_id).toBe('3');
});

it.each([
  { queue_id: 'cm_wrong' }, { movement_id: '999' }, { duplicate: false }, { duplicate: 'true' },
  { duplicate: undefined },
])('keeps the journal after an invalid confirmation %j', async change => {
  const a = await savedLinkAtReplacementTill();
  vi.mocked(fetch).mockResolvedValueOnce(Response.json({ ...a.acknowledgment, ...change }));
  expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
  expect(a.latest()).toEqual(a.saved);
  expect(fetch).toHaveBeenCalledTimes(2);
});

it.each([403, 409, 500, 'lost'])('never repeats a failed confirmation %s by itself', async status => {
  const a = await savedLinkAtReplacementTill();
  if (status !== 'lost') vi.mocked(fetch).mockResolvedValueOnce(new Response(null, { status: Number(status) }));
  expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
  expect((await openTab()).latest()).toEqual(a.saved);
  expect(fetch).toHaveBeenCalledTimes(2);
});

it.each(['business', 'manager', 'roster', 'branch', 'terminal', 'device', 'journal'])(
  'rejects a changed %s while checking an exact duplicate',
  async field => {
    const a = await savedLinkAtReplacementTill();
    const { useEmployeeSessionStore: staff } = await import('../../shared/stores/employeeSessionStore');
    vi.mocked(fetch).mockImplementationOnce(async () => {
      if (field === 'business') setTestBusinessToken(202, 5);
      if (field === 'device') setTestBusinessToken(101, 6);
      if (field === 'manager') a.signIn('another', '11');
      if (field === 'roster') {
        const employee = staff.getState().employee;
        if (employee) staff.setState({ employee: { ...employee, posUserId: '90' } });
      }
      if (field === 'branch') a.till.getState().setTerminalContext(9, 8, '101');
      if (field === 'terminal') a.till.getState().setTerminalContext(4, 9, '101');
      if (field === 'journal') {
        const changed = { ...a.saved, lastError: 'Different snapshot' };
        localStorage.setItem('pos-cash-movement-queue:101:recovery:' + a.saved.id, JSON.stringify(changed));
      }
      return Response.json(a.acknowledgment);
    });
    expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
    setTestBusinessToken(101, 5);
    expect(a.latest().legacyLink).toEqual(a.saved.legacyLink);
    expect(fetch).toHaveBeenCalledTimes(2);
  }
);

it('never submits a confirmation for a different operator, branch, business, or device account', async () => {
  const a = await savedLinkAtReplacementTill();
  a.signIn('other', '11');
  expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
  a.signIn('renewed');
  a.till.getState().setTerminalContext(5, 9, '101');
  expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
  a.till.getState().setTerminalContext(4, 8, '101');
  setTestBusinessToken(202, 5);
  expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
  setTestBusinessToken(101, 6);
  expect(await a.confirmSavedCashLink(a.saved)).toBe(false);
  expect(fetch).toHaveBeenCalledTimes(1);
});

it('does not trust proof copied to an ordinary row after its independent journal is lost', async () => {
  const a = await savedLinkAtReplacementTill();
  localStorage.removeItem('pos-cash-movement-queue:101:recovery:' + a.saved.id);
  localStorage.setItem('pos-cash-movement-queue:101:queue:' + a.saved.id, JSON.stringify(a.saved));
  const b = await openTab();
  const { confirmSavedCashLink, reviewLegacyCash } = await import('./legacyCashLink');
  expect(await b.link(b.latest())).toBe('stale');
  expect(await reviewLegacyCash(b.latest())).toBeNull();
  expect(await confirmSavedCashLink(b.latest())).toBe(false);
  expect(b.latest()).toEqual(a.saved);
  expect(fetch).toHaveBeenCalledTimes(1);
});
