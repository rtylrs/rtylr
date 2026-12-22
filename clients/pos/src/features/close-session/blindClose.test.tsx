import { getTenantKey } from '@voxire/api';
import { currencyKey, draftScopeParts } from './draftCurrencies';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { adoptDrawer } from '../open-session/registerDiscovery';
import { activeCloseScope } from './closeIdentity';
import { readCloseDraft, saveCloseDraft } from './closeDraft';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { signInForClose } from './closeTestIdentity';
import CloseSessionScreen from './index';

const toast = vi.hoisted(() => ({ success: vi.fn(), info: vi.fn(), error: vi.fn(), warning: vi.fn() }));
vi.mock('react-router-dom', () => ({ useNavigate: () => vi.fn() }));
vi.mock('sonner', () => ({ toast }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../day-summary/useDaySummary', () => ({ useDaySummary: () => ({ summary: { currency: 'USD', grossSales: 925, tips: 20 } }) }));

const post = vi.fn();
const currencies = vi.fn<() => Promise<Response>>();
const cash = vi.fn<() => Promise<Response>>();
const denied = () => Response.json({ error: 'Forbidden' }, { status: 403 });
const base = { currency: 'JPY', minor_units: 0 };
const other = { currency: 'KWD', minor_units: 3 };
const blind = () => Response.json({
  base_currency: base,
  other_currencies: [other, { currency: 'EUR', minor_units: 2 }],
});
const pressClose = () => fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));
const enter = (currency: string, value: string) =>
  fireEvent.change(screen.getByLabelText('Counted in ' + currency), { target: { value } });
const confirm = () => fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Confirm' }));

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  useOfflineQueueStore.setState({ queue: [], online: true });
  signInForClose(42);
  useCashMovementQueueStore.setState({ queue: [] });
  useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
  cash.mockImplementation(async () => denied());
  currencies.mockImplementation(async () => blind());
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (url.endsWith('/sessions/current')) {
      return Response.json({ has_open_session: true, session: { id: '42', location_id: '4' } });
    }
    if (url.endsWith('/42/cash')) return cash();
    if (url.endsWith('/42/count-currencies')) return currencies();
    if (url.endsWith('/42/bound-close') && typeof init?.body === 'string') {
      return post(JSON.parse(init.body)) ?? Response.json({ message: 'Closed', replayed: false });
    }
    throw new Error('Unexpected request');
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  localStorage.clear();
  vi.unstubAllGlobals();
  clearTestBusinessToken();
});

it('requires a base count and reviews explicit zero, three decimals and omission without any estimates', async () => {
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in JPY');
  expect(screen.queryByText(/Expected|Variance|Cash sales|Cash refunds|Gross sales|Tips|925/)).toBeNull();
  pressClose();
  expect(screen.queryByRole('dialog')).toBeNull();
  enter('JPY', '0');
  enter('KWD', '3.075');
  pressClose();
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('EUR not counted')).toBeTruthy();
  expect(dialog.getByText('3.075')).toBeTruthy();
  expect(dialog.getByText('0')).toBeTruthy();
  expect(screen.queryByText(/Expected|Variance|Cash sales|Cash refunds|Gross sales|Tips|925/i)).toBeNull();
  expect(post).not.toHaveBeenCalled();
  confirm();
  await waitFor(() => expect(post).toHaveBeenCalledOnce());
  expect(post.mock.calls[0][0]).toMatchObject({
    closing_float: 0, counts: [{ currency: 'KWD', counted: 3.075 }], mode: 'verified_current',
  });
  expect(currencies).toHaveBeenCalledTimes(4);
});

it.each([['JPY','0.1'],['EUR','1e-3'],['KWD','1.0001'],['KWD','-1']])(
  'rejects invalid %s input %s before review',
  async (code, input) => {
    render(<CloseSessionScreen />);
    await screen.findByLabelText('Counted in JPY');
    enter('JPY', '2');
    enter(code, input);
    pressClose();
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith('Enter a valid counted cash amount.'));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(post).not.toHaveBeenCalled();
  }
);

it('retains edits on cancel and discards them on a different business', async () => {
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in JPY');
  enter('JPY', '8');
  pressClose();
  await screen.findByRole('dialog');
  fireEvent.keyDown(document, { key: 'Escape' });
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(screen.getByDisplayValue('8')).toBeTruthy();
  act(() => { clearTestBusinessToken(); signInForClose(42, '8', 1, 202); });
  await screen.findByLabelText('Counted in JPY');
  expect(screen.queryByDisplayValue('8')).toBeNull();
  expect(post).not.toHaveBeenCalled();
});

it('rejects a stale review after a precision change and retains exact currency inputs', async () => {
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in JPY');
  enter('JPY', '9');
  enter('KWD', '1.234');
  pressClose();
  await screen.findByRole('dialog');
  currencies.mockResolvedValueOnce(Response.json({
    base_currency: base,
    other_currencies: [{ ...other, minor_units: 2 }, { currency: 'EUR', minor_units: 2 }],
  }));
  confirm();
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(screen.getByDisplayValue('1.234')).toBeTruthy();
  expect(post).not.toHaveBeenCalled();
});

it('clears visible figures on denial even while the independent currency read waits', async () => {
  cash.mockResolvedValueOnce(Response.json({ cash: { currency: 'JPY', expected_cash: 755 } }));
  render(<CloseSessionScreen />);
  await screen.findByText('Expected cash in drawer');
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '750' } });
  let finish!: (response: Response) => void;
  currencies.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  pressClose();
  await waitFor(() => expect(currencies).toHaveBeenCalledOnce());
  expect(screen.queryByText(/Expected|Variance|755/)).toBeNull();
  await act(async () => finish(blind()));
  expect(screen.getByDisplayValue('750')).toBeTruthy();
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(post).not.toHaveBeenCalled();
});

it('reviews an explicit zero at currency 51 and never sends a blocked recheck', async () => {
  const many = Array.from({ length: 51 }, (_, i) => ({
    currency: 'A' + String.fromCharCode(65 + Math.floor(i / 26)) + String.fromCharCode(65 + i % 26),
    minor_units: 2,
  }));
  currencies.mockImplementation(async () => Response.json({ base_currency: base, other_currencies: many }));
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in ABY');
  enter('JPY', '7');
  enter('ABY', '0');
  pressClose();
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('0.00')).toBeTruthy();
  expect(dialog.getAllByText(/not counted/)).toHaveLength(50);
  currencies.mockResolvedValueOnce(denied());
  confirm();
  await screen.findByRole('alert');
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(post).not.toHaveBeenCalled();
});

it.each(['granted', 'denied', 'successor', 'other PIN', 'cash revoked'])(
  'abandons a reviewed count when final verification changes under the send turn (%s)',
  async change => {
    render(<CloseSessionScreen />);
    await screen.findByLabelText('Counted in JPY');
    enter('JPY', '333');
    pressClose();
    await screen.findByRole('dialog');
    cash.mockImplementationOnce(async () => denied()).mockImplementationOnce(async () => {
      if (change === 'granted') return Response.json({ cash: { currency: 'JPY', expected_cash: 755 } });
      if (change === 'successor') signInForClose(43);
      if (change === 'other PIN') signInForClose(42, '9');
      if (change === 'cash revoked') useRegisterSessionStore.setState(s => ({ cashRevision: s.cashRevision + 1 }));
      return denied();
    });
    if (change === 'denied') currencies.mockResolvedValueOnce(blind()).mockResolvedValueOnce(denied());
    confirm();
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(useRegisterSessionStore.getState().submittingOrigin).toBeUndefined());
    expect(screen.queryByText(/755|Variance/)).toBeNull();
    if (change === 'successor' || change === 'other PIN') expect(screen.queryByDisplayValue('333')).toBeNull();
    else expect(screen.getByDisplayValue('333')).toBeTruthy();
    expect(post).not.toHaveBeenCalled();
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(0);
  }
);

it('hides other operators and scopes, then removes failed cash details immediately on a delayed refusal', async () => {
  for (const [employee, business, branch, amount] of [[8,101,4,543],[7,101,4,544],[8,202,4,545],[8,101,5,546]]) {
    const entry = useCashMovementQueueStore.getState().enqueue({
      businessId: String(business),
      action: 'paid_out',
      payload: { branch_id: branch, session_id: 42, employee_id: employee, currency: 'JPY', amount,
        client_entry_id: 'entry-' + [employee, business, branch].join('-') },
    });
    useCashMovementQueueStore.getState().markFailed(entry.id, 'private ' + [employee, business, branch].join('-'));
  }
  cash.mockResolvedValueOnce(Response.json({ cash: { currency: 'JPY', expected_cash: 755 } }));
  render(<CloseSessionScreen />);
  await screen.findByText('Expected cash in drawer');
  expect(screen.getByText(/543/)).toBeTruthy();
  expect(screen.getByText('failed')).toBeTruthy();
  expect(screen.queryByText(/private|544|545|546/)).toBeNull();
  let finish!: (response: Response) => void;
  cash.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  fireEvent(window, new Event('focus'));
  await waitFor(() => expect(cash).toHaveBeenCalledTimes(2));
  const hidden = () => {
    expect(screen.queryByRole('button', { name: 'Send' })).toBeNull();
    expect(screen.queryByText(/private|54[3-6]|Sara/)).toBeNull();
    expect(screen.getByRole('button', { name: 'Offline Queue' })).toBeTruthy();
  };
  hidden();
  await act(async () => finish(denied()));
  await screen.findByLabelText('Counted in JPY');
  hidden();
  currencies.mockResolvedValueOnce(denied());
  fireEvent(window, new Event('focus'));
  await screen.findByRole('alert');
  hidden();
});

it('never restores authorized money after the last cash check is refused and the currency read times out', async () => {
  const visible = () => Response.json({ cash: { currency: 'JPY', expected_cash: 755 } });
  cash.mockResolvedValueOnce(visible()).mockResolvedValueOnce(visible());
  let finish!: (response: Response) => void;
  currencies.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  render(<CloseSessionScreen />);
  await screen.findByText('Expected cash in drawer');
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '730' } });
  vi.useFakeTimers();
  try {
    await act(async () => {
      pressClose();
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(currencies).toHaveBeenCalledOnce();
    await act(async () => { await vi.advanceTimersByTimeAsync(61000); });
    expect(screen.queryByText(/Expected cash|755|Variance/)).toBeNull();
    expect(screen.getByRole('alert')).toBeTruthy();
    await act(async () => finish(blind()));
    expect(screen.queryByText(/Expected cash|755|Variance/)).toBeNull();
    expect(screen.getByDisplayValue('730')).toBeTruthy();
    expect(post).not.toHaveBeenCalled();
    expect(useSessionCloseQueueStore.getState().latest()).toEqual([]);
  } finally {
    vi.useRealTimers();
  }
});

function verifiedDrawer() {
  const scope = activeCloseScope();
  if (!scope) throw new Error('Missing cashier');
  adoptDrawer(scope, 100);
  return scope;
}

async function countOffline() {
  const scope = verifiedDrawer();
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in JPY');
  enter('JPY', '0');
  enter('KWD', '3.075');
  cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  fireEvent(window, new Event('offline'));
  const save = await screen.findByRole('button', { name: 'Save count on this device' });
  expect(screen.queryByText(/Expected|Variance|925|755/)).toBeNull();
  expect(screen.queryByRole('button', { name: 'Close Session' })).toBeNull();
  return { scope, save };
}

async function savedOffline() {
  const { scope, save } = await countOffline();
  fireEvent.click(save);
  await screen.findByText(/Count saved on this device/);
  expect(post).not.toHaveBeenCalled();
  expect(useSessionCloseQueueStore.getState().latest()).toEqual([]);
  return scope;
}

it('restores only typed counts on an offline restart and waits for online confirmation', async () => {
  const scope = await savedOffline();
  const draft = readCloseDraft(scope);
  expect(draft?.counts.map(c => c.input)).toEqual(['0', '3.075', '']);
  cleanup();
  cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  render(<CloseSessionScreen />);
  await screen.findByText(/Count saved on this device/);
  expect(screen.getByDisplayValue('3.075')).toBeTruthy();
  expect(screen.queryByRole('dialog')).toBeNull();
  fireEvent(window, new Event('online'));
  fireEvent.click(await screen.findByRole('button', { name: 'Review saved count' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('EUR not counted')).toBeTruthy();
  expect(dialog.getByText('3.075')).toBeTruthy();
  expect(dialog.getByText('0')).toBeTruthy();
  expect(post).not.toHaveBeenCalled();
  fireEvent.keyDown(document, { key: 'Escape' });
  expect(readCloseDraft(scope)).toEqual(draft);
  fireEvent.click(screen.getByRole('button', { name: 'Review saved count' }));
  await screen.findByRole('dialog');
  confirm();
  await waitFor(() => expect(post).toHaveBeenCalledOnce());
  expect(post.mock.calls[0][0]).toMatchObject({ closing_float: 0, counts: [{ currency: 'KWD', counted: 3.075 }] });
});

it('keeps typed counts if the device fails to save the draft', async () => {
  const { scope, save } = await countOffline();
  const original = localStorage.setItem.bind(localStorage);
  const write = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (key.startsWith('pos-unsent-drawer-count:')) throw new Error('Quota exceeded');
    original(key, value);
  });
  try {
    fireEvent.click(save);
    await screen.findByText(/Could not save the count/);
  } finally {
    write.mockRestore();
  }
  expect(readCloseDraft(scope)).toBeNull();
  expect(screen.getByDisplayValue('3.075')).toBeTruthy();
  expect(post).not.toHaveBeenCalled();
});

it.each(['PIN', 'denied', 'currency', 'precision', 'pending', 'other tab', 'movement'])(
  'invalidates the restored count review on %s', async change => {
    const scope = await savedOffline();
    const draft = readCloseDraft(scope);
    if (!draft) throw new Error('Count was not saved');
    fireEvent(window, new Event('online'));
    fireEvent.click(await screen.findByRole('button', { name: 'Review saved count' }));
    await screen.findByRole('dialog');
    if (change === 'PIN') act(() => { signInForClose(42, '9'); verifiedDrawer(); });
    if (change === 'denied') {
      currencies.mockResolvedValueOnce(denied());
      fireEvent(window, new Event('focus'));
      await screen.findByRole('alert');
    }
    if (change === 'currency' || change === 'precision') {
      currencies.mockResolvedValueOnce(Response.json({
        base_currency: base, other_currencies: [
          change === 'currency' ? { currency: 'USD', minor_units: 2 } : { ...other, minor_units: 2 },
          { currency: 'EUR', minor_units: 2 },
        ],
      }));
      fireEvent(window, new Event('focus'));
      await screen.findByText(/Currencies or decimal places changed/);
      expect(screen.getByLabelText('Counted in JPY')).toHaveProperty('value', '');
      expect(readCloseDraft(scope)).toEqual(draft);
      enter('JPY', '12');
      fireEvent.click(screen.getByRole('button', { name: 'Replace saved count' }));
      await waitFor(() => expect(readCloseDraft(scope)?.counts[0].input).toBe('12'));
    }
    if (change === 'pending') {
      act(() => { useOfflineQueueStore.getState().enqueue({ sessionId: '42', items: [] }); });
      if (screen.queryByRole('dialog')) confirm();
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    }
    if (change === 'other tab') {
      await saveCloseDraft(scope, [{ ...draft.counts[0], input: '107' }, ...draft.counts.slice(1)], draft.revision);
      const key = getTenantKey('pos-unsent-drawer-count', draftScopeParts(scope));
      if (!key) throw new Error('Missing draft scope');
      fireEvent(window, new StorageEvent('storage', { key }));
    }
    if (change === 'movement') {
      const key = 'pos-drawer-movement:101:42';
      localStorage.setItem(key, crypto.randomUUID());
      fireEvent(window, new StorageEvent('storage', { key }));
    }
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    if (change === 'PIN' || change === 'denied') expect(screen.queryByDisplayValue('3.075')).toBeNull();
    expect(post).not.toHaveBeenCalled();
    expect(useSessionCloseQueueStore.getState().latest()).toEqual([]);
  }
);

it.each(['reload', 'review', 'confirm'])(
  'keeps denied saved counts hidden during a later offline lookup after a denied %s', async step => {
    const scope = await savedOffline();
    fireEvent(window, new Event('online'));
    const review = await screen.findByRole('button', { name: 'Review saved count' });
    if (step === 'confirm') {
      fireEvent.click(review);
      await screen.findByRole('dialog');
    }
    currencies.mockResolvedValueOnce(denied());
    if (step === 'confirm') confirm();
    if (step === 'review') fireEvent.click(review);
    if (step === 'reload') fireEvent(window, new Event('focus'));
    await screen.findByRole('alert');
    cleanup();
    cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    render(<CloseSessionScreen />);
    await screen.findByRole('alert');
    expect(screen.queryByDisplayValue('3.075')).toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(readCloseDraft(scope)?.counts[1].input).toBe('3.075');
    expect(post).not.toHaveBeenCalled();
    fireEvent(window, new Event('online'));
    await screen.findByRole('button', { name: 'Review saved count' });
    expect(screen.getByDisplayValue('3.075')).toBeTruthy();
  }
);

it('requires verified currencies before a first offline count', async () => {
  verifiedDrawer();
  cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  render(<CloseSessionScreen />);
  await screen.findByRole('alert');
  expect(screen.queryByRole('button', { name: 'Save count on this device' })).toBeNull();
  expect(screen.getByRole('spinbutton')).toHaveProperty('disabled', true);
  expect(post).not.toHaveBeenCalled();
});

it('hides visible cash after going offline and never saves server amounts', async () => {
  const scope = verifiedDrawer();
  cash.mockResolvedValueOnce(Response.json({ cash: { currency: 'JPY', expected_cash: 755 } }));
  render(<CloseSessionScreen />);
  await screen.findByText('Expected cash in drawer');
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '734' } });
  cash.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  fireEvent(window, new Event('offline'));
  fireEvent.click(await screen.findByRole('button', { name: 'Save count on this device' }));
  await screen.findByText(/Count saved on this device/);
  expect(screen.queryByText(/Expected|Variance|925|755/)).toBeNull();
  expect(readCloseDraft(scope)?.counts).toEqual([{ currency: 'JPY', minorUnits: 0, input: '734' }]);
  const metadata = currencyKey(scope);
  if (!metadata) throw new Error('Missing currency list');
  expect(JSON.parse(localStorage.getItem(metadata) ?? 'null')).toEqual([{ currency: 'JPY', minorUnits: 0 }]);
  expect(post).not.toHaveBeenCalled();
});

it('rechecks unsaved direct blind reviews even before a cross-tab movement event arrives', async () => {
  verifiedDrawer();
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in JPY');
  enter('JPY', '8');
  pressClose();
  await screen.findByRole('dialog');
  localStorage.setItem('pos-drawer-movement:101:42', crypto.randomUUID());
  confirm();
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(post).not.toHaveBeenCalled();
  expect(screen.getByDisplayValue('8')).toBeTruthy();
});

it('keeps an acknowledged validation refusal editable on the same drawer', async () => {
  verifiedDrawer();
  render(<CloseSessionScreen />);
  await screen.findByLabelText('Counted in JPY');
  enter('JPY', '9');
  post.mockReturnValueOnce(Response.json({ error: 'Rejected' }, { status: 422 }));
  pressClose();
  await screen.findByRole('dialog');
  confirm();
  await waitFor(() => expect(toast.error).toHaveBeenCalled());
  expect(useSessionCloseQueueStore.getState().latest()).toEqual([]);
  fireEvent(window, new Event('focus'));
  await screen.findByLabelText('Counted in JPY');
  enter('JPY', '12');
  pressClose();
  await screen.findByRole('dialog');
  confirm();
  await waitFor(() => expect(post).toHaveBeenCalledTimes(2));
});

it('checks the restored count when the connection returns during a save', async () => {
  const { save, scope } = await countOffline();
  let release!: () => void;
  const holding = submitInCloseTurn(() => new Promise<void>(resolve => { release = resolve; }));
  await waitFor(() => expect(release).toBeTypeOf('function'));
  fireEvent.click(save);
  expect(save).toHaveProperty('disabled', true);
  fireEvent(window, new Event('online'));
  await act(async () => {
    release();
    await holding;
  });
  await screen.findByRole('button', { name: 'Review saved count' });
  expect(readCloseDraft(scope)?.counts[1].input).toBe('3.075');
  expect(post).not.toHaveBeenCalled();
});

it.each([400, 422])('restores a refused draft for fresh review and correction after HTTP %s', async code => {
  const scope = await savedOffline();
  const draft = readCloseDraft(scope);
  fireEvent(window, new Event('online'));
  fireEvent.click(await screen.findByRole('button', { name: 'Review saved count' }));
  await screen.findByRole('dialog');
  post.mockReturnValueOnce(Response.json({ error: 'Rejected' }, { status: code }));
  confirm();
  await waitFor(() => expect(toast.error).toHaveBeenCalled());
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(useSessionCloseQueueStore.getState().latest()).toHaveLength(0);
  expect(post).toHaveBeenCalledTimes(1);
  if (code === 400) {
    cleanup();
    verifiedDrawer();
    expect(readCloseDraft(scope)).toEqual(draft);
    render(<CloseSessionScreen />);
  } else {
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  }
  await screen.findByRole('button', { name: 'Review saved count' });
  expect(screen.getByDisplayValue('0')).toBeTruthy();
  expect(screen.getByDisplayValue('3.075')).toBeTruthy();
  expect(screen.getByLabelText('Counted in EUR')).toHaveProperty('value', '');
  enter('KWD', '3.050');
  fireEvent.click(screen.getByRole('button', { name: 'Replace saved count' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Review saved count' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('3.050')).toBeTruthy();
  expect(post).toHaveBeenCalledTimes(1);
  confirm();
  await waitFor(() => expect(post).toHaveBeenCalledTimes(2));
  expect(post.mock.calls[1][0]).toMatchObject({ closing_float: 0, counts: [{ currency: 'KWD', counted: 3.05 }] });
});

it('retains the failed close for review if the refused draft cannot be restored', async () => {
  await savedOffline();
  fireEvent(window, new Event('online'));
  fireEvent.click(await screen.findByRole('button', { name: 'Review saved count' }));
  await screen.findByRole('dialog');
  post.mockReturnValueOnce(Response.json({ error: 'Rejected' }, { status: 422 }));
  const original = localStorage.setItem.bind(localStorage);
  const write = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    if (key.startsWith('pos-unsent-drawer-count:')) throw new Error('Quota exceeded');
    original(key, value);
  });
  try {
    confirm();
    await waitFor(() => expect(toast.error).toHaveBeenCalled());
    expect(useSessionCloseQueueStore.getState().latest()).toMatchObject([{
      status: 'failed', payload: { closingFloat: 0, counts: [{ currency: 'KWD', counted: 3.075 }] },
    }]);
    expect(post).toHaveBeenCalledOnce();
  } finally {
    write.mockRestore();
  }
});

it('keeps a replacement count after an older draft is refused', async () => {
  const scope = await savedOffline();
  const key = getTenantKey('pos-unsent-drawer-count', draftScopeParts(scope));
  if (!key) throw new Error('Missing draft');
  const newer = JSON.stringify({
    revision: 'another-tab',
    counts: [{ currency: 'JPY', minorUnits: 0, input: '431' }],
  });
  fireEvent(window, new Event('online'));
  fireEvent.click(await screen.findByRole('button', { name: 'Review saved count' }));
  await screen.findByRole('dialog');
  post.mockImplementationOnce(() => {
    localStorage.setItem(key, newer);
    return Response.json({ error: 'Rejected' }, { status: 400 });
  });
  confirm();
  await waitFor(() => expect(toast.error).toHaveBeenCalled());
  expect(localStorage.getItem(key)).toBe(newer);
  expect(useSessionCloseQueueStore.getState().latest()).toMatchObject([{ status: 'failed' }]);
  expect(post).toHaveBeenCalledOnce();
});
