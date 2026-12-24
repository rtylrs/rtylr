import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, makeTestJwt, setTestBusinessToken } from '../../../test/tokenHelper';

const pinSignOut = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ pinSignOut }),
}));

import { useEmployeeSessionStore, type Employee } from '../../stores/employeeSessionStore';
import { setActiveLocationScope } from '../storage/posTenantStorage';
import { queueSignOut, sendSignOuts } from './signOutQueue';

const NOW = '2026-12-12T08:00:00.000Z';
const EXPIRES = Date.parse('2026-12-12T20:00:00Z') / 1000;

/** The token of a PIN sign-in at a till of business 101 signed in as account 1. */
const token = (claims: Record<string, unknown> = {}): string =>
  makeTestJwt({ bid: 101, did: 1, uid: 42, exp: EXPIRES, ...claims });

function maya(overrides: Partial<Employee> = {}): Employee {
  return {
    id: '42',
    posUserId: '7',
    locationId: 3,
    name: 'Maya',
    role: 'cashier',
    capabilities: {
      canVoid: false,
      canRefund: false,
      canOpenDrawer: false,
      canApplyDiscount: false,
      maxDiscountPct: 0,
    },
    operatorToken: token(),
    operatorTokenExpiresAt: '2026-12-12T20:00:00Z',
    ...overrides,
  };
}

const refusal = (statusCode: number): Error => Object.assign(new Error('refused'), { statusCode });
const stored = (): string => localStorage.getItem('pos-sign-outs:101') ?? '';
const sentTokens = (): unknown[] => pinSignOut.mock.calls.map(([row]) => row.operatorToken);

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date(NOW));
  localStorage.clear();
  setTestBusinessToken(101);
  setActiveLocationScope(3);
  pinSignOut.mockReset().mockResolvedValue({ success: true });
});

afterEach(() => {
  clearTestBusinessToken();
  setActiveLocationScope(null);
  vi.useRealTimers();
});

describe('signOutQueue', () => {
  it('signs the person out at once, and tells the server later when the till was offline', async () => {
    useEmployeeSessionStore.setState({ employee: maya(), isActive: true });
    pinSignOut.mockRejectedValueOnce(new TypeError('Failed to fetch'));

    useEmployeeSessionStore.getState().endSession();
    expect(useEmployeeSessionStore.getState()).toMatchObject({ employee: null, isActive: false });
    await sendSignOuts();
    expect(stored()).toContain(token());

    vi.setSystemTime(new Date('2026-12-12T11:00:00Z'));
    await sendSignOuts();
    expect(pinSignOut).toHaveBeenLastCalledWith(
      { operatorToken: token(), occurredAt: NOW },
      { headers: { 'X-Business-Id': '101' } }
    );
    expect(stored()).toBe('');
    await sendSignOuts();
    expect(pinSignOut).toHaveBeenCalledTimes(2);
  });

  it.each([401, 403, 404, 408, 429, 500, 503])('keeps a sign-out the server answered with %i', async (status) => {
    queueSignOut(token());
    pinSignOut.mockRejectedValueOnce(refusal(status));
    await sendSignOuts();
    expect(stored()).toContain(token());
    await sendSignOuts();
    expect(stored()).toBe('');
  });

  it.each([400, 422])('drops a sign-out refused for good with %i and sends the next', async (status) => {
    const next = token({ uid: 43 });
    queueSignOut(token());
    queueSignOut(next);
    pinSignOut.mockRejectedValueOnce(refusal(status));
    await sendSignOuts();
    expect(sentTokens()).toEqual([token(), next]);
    expect(stored()).toBe('');
  });

  it('keeps one row for a sign-in, however often it is ended', () => {
    queueSignOut(token());
    vi.setSystemTime(new Date('2026-12-12T09:00:00Z'));
    queueSignOut(token());
    expect(JSON.parse(stored()).state).toEqual([{ operatorToken: token(), occurredAt: NOW }]);
  });

  it('waits for the account and the business the person signed in under', async () => {
    queueSignOut(token());
    setTestBusinessToken(101, 9);
    await sendSignOuts();
    setTestBusinessToken(202);
    await sendSignOuts();
    expect(pinSignOut).not.toHaveBeenCalled();

    setTestBusinessToken(101);
    await sendSignOuts();
    expect(sentTokens()).toEqual([token()]);
  });

  it('gives up a week after the sign-in ended, when the server no longer takes it', async () => {
    queueSignOut(token());
    vi.setSystemTime(new Date('2026-12-19T20:00:01Z'));
    await sendSignOuts();
    expect(pinSignOut).not.toHaveBeenCalled();
    expect(stored()).toBe('');
  });

  it('sends a sign-out made while an earlier one is being sent', async () => {
    const next = token({ uid: 43 });
    queueSignOut(token());
    pinSignOut.mockImplementationOnce(async () => {
      queueSignOut(next);
      return { success: true };
    });
    await sendSignOuts();
    expect(sentTokens()).toEqual([token(), next]);
    expect(stored()).toBe('');
  });

  it('signs the person out even when the stored list is broken', () => {
    localStorage.setItem('pos-sign-outs:101', '{broken');
    useEmployeeSessionStore.setState({ employee: maya(), isActive: true });
    useEmployeeSessionStore.getState().endSession();
    expect(useEmployeeSessionStore.getState().isActive).toBe(false);
    expect(stored()).toContain(token());
  });

  it('never keeps a token it cannot read', () => {
    for (const unreadable of [null, undefined, '', 'signed.employee.token', token({ bid: 'x' })]) {
      queueSignOut(unreadable);
    }
    expect(stored()).toBe('');
  });

  it('ends a sign-in that ran out while the till was closed', async () => {
    const save = (employee: Employee) =>
      localStorage.setItem(
        'employee-session:101',
        JSON.stringify({ state: { employee, isActive: true }, version: 0 })
      );
    save(maya());
    await useEmployeeSessionStore.persist.rehydrate();
    expect(stored()).toBe('');

    vi.setSystemTime(new Date('2026-12-13T07:00:00Z'));
    await useEmployeeSessionStore.persist.rehydrate();
    expect(useEmployeeSessionStore.getState().isActive).toBe(false);
    expect(stored()).toContain(token());
  });

  it('does not bring back a sign-in it ended while no register was chosen', async () => {
    useEmployeeSessionStore.setState({ employee: maya(), isActive: true });
    setActiveLocationScope(null);
    await useEmployeeSessionStore.persist.rehydrate();
    expect(stored()).toContain(token());

    setActiveLocationScope(3);
    await useEmployeeSessionStore.persist.rehydrate();
    expect(useEmployeeSessionStore.getState()).toMatchObject({ employee: null, isActive: false });
  });
});
