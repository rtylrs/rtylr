import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER } from '@voxire/api';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { installFakeLocks, removeFakeLocks } from '../../test/fakeLocks';
import { closeAllTabs, leaveRoom, shareStorageBetweenTabs } from '../../test/__tests__/browserStorage';
import type { QueuedCashMovement } from '../../shared/stores/cashMovementQueueStore';

const proof = { movementId: '57', currency: 'KWD', evidence: 'Shift slip 731' };
const payload = {
  branch_id: 4,
  session_id: 30,
  terminal_id: 3,
  employee_id: 7,
  amount: 1.257,
  reason: 'Deposit',
};
async function openTab() {
  vi.resetModules();
  const { useCashMovementQueueStore: cash } = await import('../../shared/stores/cashMovementQueueStore');
  const { useEmployeeSessionStore: staff } = await import('../../shared/stores/employeeSessionStore');
  const { useUserStore } = await import('../../shared/stores/userStore');
  const { hydratePosBusinessStores } = await import('../../shared/services/storage/tenantHydration');
  const { linkLegacyCashMovement: link } = await import('./legacyCashLink');
  await hydratePosBusinessStores('101');
  useUserStore.setState({
    isAuthenticated: true,
    userId: '5',
    businessId: '101',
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
  signIn('synthetic-token');
  const latest = () => cash.getState().latest()[0];
  function fail() {
    const entry = cash.getState().enqueue({ action: 'drop', payload });
    cash.getState().markFailed(entry.id, 'Failed to fetch');
    return latest();
  }
  return { link, cash, fail, latest, signIn };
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
  removeFakeLocks();
  vi.restoreAllMocks();
  clearTestBusinessToken();
});

it('persists evidence before POST and reuses exactly that link after a lost answer and restart', async () => {
  const a = await openTab();
  const entry = a.fail();
  const stored = () => localStorage.getItem('pos-cash-movement-queue:101:queue:' + entry.id);
  let before: string | null = null;
  vi.mocked(fetch).mockImplementationOnce(async () => {
    before = stored();
    throw new Error('Failed to fetch');
  });
  expect(await a.link(entry, proof)).toBe('uncertain');
  expect(before).toContain(proof.evidence);
  expect(before).not.toContain('synthetic-token');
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
  expect(await sendOneClose(close.id, true)).toEqual({ sent: false, left: 1 });
  expect(fetch).not.toHaveBeenCalled();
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
  for (const sessionId of [30, 31])
    closes.getState().enqueue({ sessionId, expected: 100, closingFloat: 100, variance: 0 });
  const send = vi.fn(async () => undefined);
  await syncPendingCashMovements(send);
  expect(send).not.toHaveBeenCalled();
  await syncPendingSessionCloses(send);
  expect(send.mock.calls).toMatchObject([[{ sessionId: 31 }, '101', { sessionId: 31 }]]);
  setTestBusinessToken(202, 5);
  const { countWaiting } = await import('./sessionQueue');
  expect(countWaiting(30)).toBe(0);
});

it('requires a manager on the roster before saving any evidence', async () => {
  const a = await openTab();
  const entry = a.fail();
  a.signIn('cashier-token', '9', 4, 'cashier');
  expect(await a.link(entry, proof)).toBe('denied');
  expect(a.latest().legacyLink).toBeUndefined();
  expect(fetch).not.toHaveBeenCalled();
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

it('cleans up both stored copies of the evidence and keeps other cash and drawer totals', async () => {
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

it('removes evidence when a quota limit left the only copy in the compatibility list', async () => {
  const a = await openTab();
  const entry = a.fail();
  const rowKey = 'pos-cash-movement-queue:101:queue:' + entry.id;
  const store = localStorage.setItem.bind(localStorage);
  vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (key === rowKey) throw new DOMException('Full', 'QuotaExceededError');
    store(key, value);
  });
  vi.mocked(fetch).mockResolvedValueOnce(reply(entry));
  expect(await a.link(entry, proof)).toBe('linked');
  expect(localStorage.getItem('pos-cash-movement-queue:101')).not.toContain(proof.evidence);
  expect((await openTab()).latest()).toBeUndefined();
});
