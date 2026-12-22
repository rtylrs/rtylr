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
      post(JSON.parse(init.body));
      return Response.json({ message: 'Closed', replayed: false });
    }
    throw new Error('Unexpected request');
  });
});

afterEach(() => {
  cleanup();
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
  for (const [employee, business, branch] of [[8,101,4],[7,101,4],[8,202,4],[8,101,5]]) {
    const entry = useCashMovementQueueStore.getState().enqueue({
      businessId: String(business),
      action: 'paid_out',
      payload: { branch_id: branch, session_id: 42, employee_id: employee, currency: 'JPY', amount: 543,
        client_entry_id: 'entry-' + [employee, business, branch].join('-') },
    });
    useCashMovementQueueStore.getState().markFailed(entry.id, 'private ' + [employee, business, branch].join('-'));
  }
  cash.mockResolvedValueOnce(Response.json({ cash: { currency: 'JPY', expected_cash: 755 } }));
  render(<CloseSessionScreen />);
  await screen.findByText('Expected cash in drawer');
  expect(screen.getByText('private 8-101-4')).toBeTruthy();
  expect(screen.queryByText(/private 7|private 8-202|private 8-101-5/)).toBeNull();
  let finish!: (response: Response) => void;
  cash.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  fireEvent(window, new Event('focus'));
  await waitFor(() => expect(cash).toHaveBeenCalledTimes(2));
  const hidden = () => {
    expect(screen.queryByRole('button', { name: 'Send' })).toBeNull();
    expect(screen.queryByText(/private|543|Sara/)).toBeNull();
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
