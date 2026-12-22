import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { useUserStore } from '../../shared/stores/userStore';
import { clearTestBusinessToken, makeTestJwt } from '../../test/tokenHelper';
import { closeIdentity } from './closeIdentity';
import { useCloseIdentity } from './useCloseIdentity';
import { readSessionCount } from './sessionCount';

const base = { currency: 'JPY', minor_units: 0 };
const other = { currency: 'KWD', minor_units: 3 };
const denied = () => Response.json({ error: 'Forbidden' }, { status: 403 });
const list = (id = 5) =>
  Response.json({ sessions: [{ id: String(id), staff_id: '7', status: 'open' }] });
const currencies = () => Response.json({ base_currency: base, other_currencies: [other] });
const lookup = vi.fn<() => Promise<Response>>();
const cash = vi.fn<() => Promise<Response>>();
const blind = vi.fn<() => Promise<Response>>();
let business: number;
let account: number;
const read = () => readSessionCount(closeIdentity());

function employee(id: string) {
  useEmployeeSessionStore.setState({
    isActive: true,
    employee: {
      id,
      posUserId: id,
      name: 'Cashier',
      role: 'cashier',
      locationId: 4,
      capabilities: {
        canVoid: false,
        canRefund: false,
        canOpenDrawer: true,
        canApplyDiscount: false,
        maxDiscountPct: 0,
      },
    },
  });
}

beforeEach(() => {
  clearTestBusinessToken();
  business = 101;
  account = 7;
  vi.spyOn(document, 'cookie', 'get').mockImplementation(
    () => 'token=' + makeTestJwt({ business_id: business, user_id: account })
  );
  useUserStore.setState({ userId: '7', businessId: '101' });
  useEmployeeSessionStore.setState({ isActive: false, employee: null });
  useTerminalContextStore.setState({ businessId: null, terminalId: null, locationId: null });
  useRegisterSessionStore.getState().setActiveSession({ id: 5, openingFloat: 0 });
  useTillCurrencyStore.setState({ drawerCurrency: 'EUR' });
  lookup.mockReset().mockImplementation(async () => list());
  cash.mockReset().mockImplementation(async () => denied());
  blind.mockReset().mockImplementation(async () => currencies());
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method !== 'GET') throw new Error('Unexpected write');
    if (url.endsWith('/sessions')) return lookup();
    if (url.endsWith('/sessions/5/cash')) return cash();
    if (url.endsWith('/sessions/5/count-currencies')) return blind();
    throw new Error('Unexpected request');
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  clearTestBusinessToken();
});

it('returns only count currencies and explicit precision for a device-only locationless session', async () => {
  blind.mockResolvedValueOnce(
    Response.json({
      base_currency: { ...base, expected_cash: 500 },
      other_currencies: [{ ...other, expected_cash: 40 }],
      expected_cash: 500,
    })
  );
  expect(await read()).toEqual({
    kind: 'blind',
    baseCurrency: { currency: 'JPY', minorUnits: 0 },
    otherCurrencies: [{ currency: 'KWD', minorUnits: 3 }],
  });
  expect(useTillCurrencyStore.getState().drawerCurrency).toBe('EUR');
  expect(lookup).toHaveBeenCalledOnce();
  expect(cash).toHaveBeenCalledOnce();
  expect(blind).toHaveBeenCalledOnce();
});

it('accepts an explicitly empty list of other currencies for a signed-in cashier', async () => {
  employee('8');
  useTerminalContextStore.setState({ businessId: '101', locationId: 4, terminalId: 1 });
  blind.mockResolvedValueOnce(
    Response.json({ base_currency: { currency: 'USD', minor_units: 2 }, other_currencies: [] })
  );
  expect(await read()).toEqual({
    kind: 'blind',
    baseCurrency: { currency: 'USD', minorUnits: 2 },
    otherCurrencies: [],
  });
});

it('uses authorized cash figures without asking for blind currencies', async () => {
  cash.mockResolvedValueOnce(Response.json({ cash: { currency: 'KWD', expected_cash: 3.075 } }));
  expect(await read()).toMatchObject({
    kind: 'cash',
    cash: { currency: 'KWD', expectedCash: 3.075 },
  });
  expect(blind).not.toHaveBeenCalled();
});

it.each([
  'forbidden list',
  'missing session',
  'replacement',
  'network',
  'not found',
  'server error',
])('never infers blind access from %s', async (problem) => {
  if (problem === 'forbidden list') lookup.mockResolvedValueOnce(denied());
  if (problem === 'missing session') lookup.mockResolvedValueOnce(Response.json({ sessions: [] }));
  if (problem === 'replacement') lookup.mockResolvedValueOnce(list(6));
  if (problem === 'network') cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  if (problem === 'not found') cash.mockResolvedValueOnce(new Response(null, { status: 404 }));
  if (problem === 'server error') cash.mockResolvedValueOnce(new Response(null, { status: 503 }));
  expect(await read()).toMatchObject({ kind: 'blocked' });
  expect(blind).not.toHaveBeenCalled();
});

it.each([
  {},
  { base_currency: base },
  { other_currencies: [] },
  { base_currency: null, other_currencies: [] },
  { base_currency: { currency: 'USD' }, other_currencies: [] },
  { base_currency: base, other_currencies: null },
  { base_currency: base, other_currencies: [null] },
  ...[
    { currency: 'USD' },
    { currency: '', minor_units: 2 },
    { currency: 'abc', minor_units: 2 },
    { currency: 'USD', minor_units: '2' },
    { currency: 'USD', minor_units: 4 },
    { currency: 'USD', minor_units: -1 },
    { currency: 'KWD', minor_units: 2.5 },
    base,
  ].map((item) => ({ base_currency: base, other_currencies: [item] })),
  { base_currency: base, other_currencies: [other, other] },
])('blocks malformed or ambiguous blind data %#', async (body) => {
  blind.mockResolvedValueOnce(Response.json(body));
  expect(await read()).toMatchObject({ kind: 'blocked' });
  expect(blind).toHaveBeenCalledOnce();
});

it.each(['denial', 'offline', 'closed'])('blocks %s after the cash refusal', async (failure) => {
  if (failure === 'offline') blind.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  else
    blind.mockResolvedValueOnce(new Response(null, { status: failure === 'denial' ? 403 : 404 }));
  expect(await read()).toMatchObject({ kind: 'blocked' });
  expect(blind).toHaveBeenCalledOnce();
});

it.each(['business', 'account', 'employee', 'terminal', 'session', 'returning employee'])(
  'discards blind data after changing the %s',
  async (change) => {
    employee('8');
    useTerminalContextStore.setState({ businessId: '101', locationId: 4, terminalId: 1 });
    blind.mockImplementationOnce(async () => {
      if (change === 'business') business = 202;
      if (change === 'account') account = 10;
      if (change === 'employee') employee('9');
      if (change === 'terminal') useTerminalContextStore.setState({ terminalId: 2 });
      if (change === 'session')
        useRegisterSessionStore.getState().setActiveSession({ id: 6, openingFloat: 0 });
      if (change === 'returning employee') {
        employee('9');
        employee('8');
      }
      return currencies();
    });
    expect(await read()).toMatchObject({ kind: 'blocked' });
    expect(blind).toHaveBeenCalledOnce();
  }
);

it('does not authorize a blind read for a new cashier after an old cash refusal', async () => {
  cash.mockImplementationOnce(async () => {
    employee('9');
    return denied();
  });
  expect(await read()).toMatchObject({ kind: 'blocked' });
  expect(blind).not.toHaveBeenCalled();
});

it('discards a stale lookup without replacing the active session', async () => {
  lookup.mockImplementationOnce(async () => {
    useRegisterSessionStore.getState().setActiveSession({ id: 6, openingFloat: 0 });
    return list();
  });
  expect(await read()).toMatchObject({ kind: 'blocked' });
  expect(cash).not.toHaveBeenCalled();
  expect(useRegisterSessionStore.getState().activeSession?.id).toBe(6);
});

it('discards a late authorized cash response before remembering a currency for another session', async () => {
  cash.mockImplementationOnce(async () => {
    useRegisterSessionStore.getState().setActiveSession({ id: 6, openingFloat: 0 });
    return Response.json({ cash: { currency: 'JPY', expected_cash: 500 } });
  });
  expect(await read()).toEqual({ kind: 'blocked', reason: 'identity' });
  expect(useTillCurrencyStore.getState().drawerCurrency).toBe('EUR');
  expect(blind).not.toHaveBeenCalled();
});

it('rejects a stale confirmation before making a request', async () => {
  const origin = closeIdentity();
  employee('8');
  expect(await readSessionCount(origin)).toEqual({ kind: 'blocked', reason: 'identity' });
  expect(lookup).not.toHaveBeenCalled();
});

it('blocks a revoked blind read on confirmation without falling back to cash or a device estimate', async () => {
  const origin = closeIdentity();
  expect(await readSessionCount(origin)).toMatchObject({ kind: 'blind' });
  blind.mockResolvedValueOnce(denied());
  expect(await readSessionCount(origin)).toEqual({ kind: 'blocked', reason: 'denied' });
  expect(useRegisterSessionStore.getState().activeSession?.id).toBe(5);
  expect(useTillCurrencyStore.getState().drawerCurrency).toBe('EUR');
});

it.each(['cashier', 'session'])('invalidates a confirmation when the %s changes and returns between reads', async (change) => {
  employee('8');
  const { result, unmount } = renderHook(useCloseIdentity);
  try {
    const origin = result.current;
    expect(await readSessionCount(origin)).toMatchObject({ kind: 'blind' });
    act(() => {
      if (change === 'cashier') {
        employee('9');
        employee('8');
      } else {
        const { setActiveSession } = useRegisterSessionStore.getState();
        setActiveSession({ id: 6, openingFloat: 0 });
        setActiveSession({ id: 5, openingFloat: 0 });
      }
    });
    expect(await readSessionCount(origin)).toEqual({ kind: 'blocked', reason: 'identity' });
    expect(lookup).toHaveBeenCalledOnce();
    expect(await readSessionCount(result.current)).toMatchObject({ kind: 'blind' });
  } finally {
    unmount();
  }
});
