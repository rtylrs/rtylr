import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { UnsendableEntryError } from '../../shared/utils/errorClassify';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { activeCloseScope, drawerOwner, type CloseScope } from './closeIdentity';
import { signInForClose } from './closeTestIdentity';
import { submitBoundClose } from './boundClose';

const fetch = vi.fn<typeof globalThis.fetch>();
const request = {
  id: '42',
  closingFloat: 0,
  counts: [{ currency: 'KWD', counted: 0 }],
};
const message = 'Session closed successfully';
let scope: CloseScope;

beforeEach(() => {
  clearTestBusinessToken();
  signInForClose(42);
  const operator = activeCloseScope();
  if (!operator) throw new Error('Missing test operator');
  scope = operator;
  useRegisterSessionStore.getState().setActiveSession({ id: 42, openingFloat: null, scope });
  vi.stubGlobal('fetch', fetch.mockReset());
});

afterEach(() => {
  vi.unstubAllGlobals();
  clearTestBusinessToken();
});

function sent() {
  expect(fetch).toHaveBeenCalledOnce();
  const [url, init] = fetch.mock.calls[0];
  expect(String(url)).toMatch(/\/pos\/session\/v1\/sessions\/42\/bound-close$/);
  expect(init?.method).toBe('POST');
  expect(new Headers(init?.headers).get('X-Business-Id')).toBe('101');
  return JSON.parse(String(init?.body));
}

it('binds the device account, original drawer and PIN location and keeps explicit zeros', async () => {
  const ack = {
    message,
    replayed: false,
    counts: [
      { currency: 'USD', counted: 0, difference: 0 },
      { currency: 'EUR', expected: 3 },
      { currency: 'KWD', expected: 1.235, counted: 0, difference: -1.235 },
    ],
  };
  fetch.mockResolvedValue(Response.json(ack));
  await expect(submitBoundClose(request, scope, 'verified_current')).resolves.toEqual(ack);
  expect(sent()).toEqual({
    id: '42',
    expected_staff_id: '1',
    locationless: false,
    expected_location_id: '4',
    terminal_id: '2',
    mode: 'verified_current',
    closing_float: 0,
    counts: [{ currency: 'KWD', counted: 0 }],
  });
});

it('keeps a locationless device explicit and omits uncounted currencies', async () => {
  useEmployeeSessionStore.setState({ employee: null, isActive: false });
  useTerminalContextStore.setState({ terminalId: null, locationId: null });
  const owner = drawerOwner();
  if (owner?.kind !== 'device') throw new Error('Missing test device');
  const device = { ...owner, sessionId: 42 };
  useRegisterSessionStore
    .getState()
    .setActiveSession({ id: 42, openingFloat: null, scope: device });
  fetch.mockResolvedValue(Response.json({ message, replayed: false }));
  await submitBoundClose({ id: '42', closingFloat: 0 }, device, 'verified_current');
  expect(sent()).toEqual({
    id: '42',
    closing_float: 0,
    expected_staff_id: '1',
    mode: 'verified_current',
    locationless: true,
  });
});

it('can only recover the original close while a successor is active', async () => {
  useRegisterSessionStore.getState().setActiveSession({
    id: 43,
    openingFloat: 20,
    scope: { ...scope, sessionId: 43 },
  });
  await expect(submitBoundClose(request, scope, 'verified_current')).rejects.toBeInstanceOf(
    UnsendableEntryError
  );
  fetch.mockResolvedValue(Response.json({ message, replayed: true }));
  await expect(submitBoundClose(request, scope, 'closed_only')).resolves.toEqual({
    message,
    replayed: true,
  });
  expect(sent()).toMatchObject({
    id: '42',
    mode: 'closed_only',
    expected_staff_id: '1',
    expected_location_id: '4',
    terminal_id: '2',
  });
  expect(useRegisterSessionStore.getState().activeSession?.id).toBe(43);
});

it.each([
  () => setTestBusinessToken(202),
  () => setTestBusinessToken(101, 99),
  () => signInForClose(42, '9'),
  () => useTerminalContextStore.getState().setTerminalContext(5, 2, '101'),
  () => useTerminalContextStore.getState().setTerminalContext(4, 3, '101'),
  () => useEmployeeSessionStore.getState().endSession(),
])('requires the same business, device and operator before recovery %#', async (change) => {
  change();
  await expect(submitBoundClose(request, scope, 'closed_only')).rejects.toBeInstanceOf(
    UnsendableEntryError
  );
  expect(fetch).not.toHaveBeenCalled();
});

it.each([
  { id: '43', closingFloat: 10 },
  { id: '042', closingFloat: 10 },
  { closingFloat: 10 },
  { id: '42', closingFloat: Number.NaN },
  { id: '42', closingFloat: 10, counts: [{ currency: 'EUR' }] },
])('rejects an invalid stored request before sending %#', async (payload) => {
  await expect(submitBoundClose(payload, scope, 'closed_only')).rejects.toBeInstanceOf(
    UnsendableEntryError
  );
  expect(fetch).not.toHaveBeenCalled();
});

it.each(['verified_current', 'closed_only'] as const)(
  'never downgrades %s to the legacy route on an older server',
  async (mode) => {
    fetch.mockResolvedValue(new Response(null, { status: 404 }));
    await expect(submitBoundClose(request, scope, mode)).rejects.toMatchObject({
      statusCode: 404,
    });
    expect(sent()).toMatchObject({ mode });
  }
);

it.each([
  {},
  { message },
  { message, replayed: 'true' },
  { message, replayed: false },
  { replayed: true },
  { message, replayed: true, counts: null },
  { message, replayed: true, counts: [{}] },
  { message, replayed: true, counts: [{ currency: 'USD', counted: 0 }] },
])('keeps an invalid replay acknowledgement unresolved %#', async (body) => {
  fetch.mockResolvedValue(Response.json(body));
  await expect(submitBoundClose(request, scope, 'closed_only')).rejects.toThrow();
  expect(sent()).toMatchObject({ mode: 'closed_only' });
});

it.each([{}, { message }, { message, replayed: null }])(
  'keeps a missing first close acknowledgement unresolved %#',
  async (body) => {
    fetch.mockResolvedValue(Response.json(body));
    await expect(submitBoundClose(request, scope, 'verified_current')).rejects.toThrow();
    expect(sent()).toMatchObject({ mode: 'verified_current' });
  }
);

it('allows an original close to be replayed after restart with no active drawer', async () => {
  useRegisterSessionStore.getState().setActiveSession(null);
  fetch.mockResolvedValue(Response.json({ message, replayed: true }));
  await expect(submitBoundClose(request, scope, 'closed_only')).resolves.toEqual({
    message,
    replayed: true,
  });
  expect(sent()).toMatchObject({ id: '42', mode: 'closed_only' });
  expect(useRegisterSessionStore.getState().activeSession).toBeNull();
});
