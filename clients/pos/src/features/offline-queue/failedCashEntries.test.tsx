import { ApiError } from '@voxire/voxie/pos/session/v1/client';
import { activeCloseScope } from '../close-session/closeIdentity';
import { adoptDrawer } from '../open-session/registerDiscovery';
import { rememberCashAccess } from '../open-session/drawerAccess';
import { signInForClose } from '../close-session/closeTestIdentity';
import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { apiError, droppedConnection, fakeTillClient, resetServer, server } from '../../test/fakeTillServer';
import { switchLanguage } from '../../test/i18n';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { useCashMovementQueueStore, type CashMovementPayload } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { countUnsent } from './sessionQueue';
import OfflineQueueScreen from './index';

const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (await import('../../test/fakeTillServer')).fakeTillClient,
}));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ actions, children }: { actions?: React.ReactNode; children: React.ReactNode }) => (
    <div>
      {actions}
      {children}
    </div>
  ),
}));

const cash = useCashMovementQueueStore;

function queue(payload: Partial<CashMovementPayload>, failed: boolean) {
  const entry = cash.getState().enqueue({
    action: 'paid_out',
    payload: { branch_id: 4, session_id: 10, employee_id: 7, amount: 50, ...payload },
  });
  if (failed) cash.getState().markFailed(entry.id, 'Failed to fetch');
  return entry;
}

const signIn = (id: string, name: string) =>
  useEmployeeSessionStore.setState({
    employee: {
      ...useEmployeeSessionStore.getState().employee,
      id,
      posUserId: '70',
      locationId: 4,
      name,
      role: 'cashier',
      capabilities: { canVoid: false, canRefund: false, canOpenDrawer: false, canApplyDiscount: false, maxDiscountPct: 0 },
    },
  });

const notice = () => screen.getByRole('region', { name: 'Cash entries to review' });

beforeEach(() => {
  vi.clearAllMocks();
  resetServer();
  clearTestBusinessToken();
  signInForClose(10, '7');
  cash.setState({ queue: [] });
  useOfflineQueueStore.setState({ queue: [], online: true });
  useSessionCloseQueueStore.setState({ queue: [] });
  signIn('7', 'Rana');
  const scope = activeCloseScope();
  if (!scope) throw new Error('Missing PIN fixture');
  adoptDrawer(scope);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  Reflect.deleteProperty(fakeTillClient(), 'getSessionCountCurrencies');
  useEmployeeSessionStore.setState({ employee: null });
  clearTestBusinessToken();
});

describe('cash entries that failed before', () => {
  it('shows the amount, date, type and cashier after positive drawer verification', async () => {
    queue({ client_entry_id: 'entry-01', currency: 'LBP', amount: 895000, occurred_at: '2026-12-10T08:15:00.000Z' }, true);
    render(<OfflineQueueScreen />);
    await screen.findByText('Cash entries to review');
    const shown = within(notice());
    expect(shown.getByText('Cash movement · paid out')).toBeTruthy();
    expect(shown.getByText(/LBP\s?895,000/)).toBeTruthy();
    expect(shown.getByText(/10\/2026/)).toBeTruthy();
    expect(shown.getByText('Rana')).toBeTruthy();
    expect(screen.queryByText('Failed to fetch')).toBeNull();
    expect(screen.getByText('failed')).toBeTruthy();
  });

  it('hides an older entry from a different cashier on the same account', () => {
    const entry = queue({ client_entry_id: 'entry-01' }, true);
    cash.setState((s) => ({ queue: s.queue.map((q) => (q.id === entry.id ? { ...q, cashierName: undefined } : q)) }));
    signIn('8', 'Fadi');
    render(<OfflineQueueScreen />);
    expect(screen.queryByText('Staff member 7')).toBeNull();
    expect(screen.getByText(/Hidden cash entries.*1/)).toBeTruthy();
  });

  it('sends one only when its Send button is pressed', async () => {
    queue({ client_entry_id: 'entry-01' }, true);
    queue({ client_entry_id: 'entry-02' }, true);
    render(<OfflineQueueScreen />);
    expect(server.entries).toHaveLength(0);

    await screen.findByText('Cash entries to review');
    fireEvent.click(within(notice()).getAllByRole('button', { name: 'Send' })[0]);

    await waitFor(() => expect(cash.getState().queue).toHaveLength(1));
    expect(server.entries.map((entry) => entry.clientEntryId)).toEqual(['entry-01']);
    expect(toastMock.success).toHaveBeenCalledWith('Entry synced');
  });

  it('gives an entry without an id no Send button and says what to do instead', async () => {
    queue({}, true);
    render(<OfflineQueueScreen />);
    expect(await screen.findByText(/A manager must review/)).toBeTruthy();
    expect(screen.queryByText('Cash entries to review')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Send' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
  });

  it('turns Sync All off when only entries with their own button are left', () => {
    queue({ client_entry_id: 'entry-01' }, true);
    render(<OfflineQueueScreen />);
    expect(screen.getByRole('button', { name: 'Sync All' })).toHaveProperty('disabled', true);
  });

  const queueUndo = (session_id: number, employee_id = 7) =>
    cash.getState().enqueue({
      action: 'void',
      payload: {
        branch_id: 4, session_id, employee_id, amount: 20,
        client_entry_id: `undo-${session_id}-${employee_id}`, undoes: { client_entry_id: 'entry-0001' },
      },
    });

  it('dismisses an undo the server refused for good, without a connection', async () => {
    const undo = queueUndo(10);
    cash.getState().markFailed(undo.id, 'Failed to fetch');
    render(<OfflineQueueScreen />);
    await screen.findByText('Cash entries to review');
    // Nobody knows whether the server has it, so it can only be sent again.
    expect(within(notice()).getByRole('button').textContent).toBe('Send');

    act(() => {
      cash.getState().markFailed(undo.id, 'Refused in English', 'register_entry_reviewed');
      useOfflineQueueStore.setState({ online: false });
    });
    const dismiss = await screen.findByRole('button', { name: 'Dismiss' });
    expect(within(notice()).getAllByRole('button')).toEqual([dismiss]);
    expect(screen.getByText('A manager already decided on this entry. Ask them to correct it.')).toBeTruthy();
    fireEvent.click(dismiss);
    expect(countUnsent(10)).toBe(0);
    expect(screen.queryByText('Cash entries to review')).toBeNull();
    expect(server.entries).toHaveLength(0);
  });

  it('still offers to dismiss it in the next session, to its own cashier only', async () => {
    const old = queueUndo(9);
    cash.getState().markFailed(old.id, 'Refused in English', 'register_closed');
    queue({ client_entry_id: 'entry-02', session_id: 9 }, true);
    render(<OfflineQueueScreen />);
    fireEvent.click(await screen.findByRole('button', { name: 'Dismiss' }));
    expect(countUnsent(9)).toBe(1);
    // An ordinary entry of a session that has closed stays hidden, as before.
    expect(screen.getByText(/Hidden cash entries.*1/)).toBeTruthy();

    const other = queueUndo(9, 8);
    act(() => cash.getState().markFailed(other.id, 'Refused in English', 'register_closed'));
    expect(screen.getByText(/Hidden cash entries.*2/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull();
  });

  it('is written in Arabic and French too', async () => {
    queue({ client_entry_id: 'failed-entry' }, true);
    const waiting = queue({ client_entry_id: 'pending-cash' }, false);
    cash.getState().markWaiting(waiting.id, 'Failed to fetch', { failedAttempts: 1 });
    await switchLanguage('ar');
    const { unmount } = render(<OfflineQueueScreen />);
    expect(await screen.findByText('حركات نقدية للمراجعة')).toBeTruthy();
    expect(screen.queryByText('Failed to fetch')).toBeNull();
    expect(screen.getByText('فشل الإرسال')).toBeTruthy();
    unmount();
    await switchLanguage('fr');
    render(<OfflineQueueScreen />);
    expect(await screen.findByText('Mouvements d’espèces à vérifier')).toBeTruthy();
    expect(screen.queryByText('Failed to fetch')).toBeNull();
    expect(screen.getByText('en échec')).toBeTruthy();
  });
});

describe('the queue screen', () => {
  it('discards orders after confirmation and protects pending and failed cash', async () => {
    queue({ client_entry_id: 'entry-01', amount: 12.5 }, false);
    queue({ client_entry_id: 'entry-02', amount: 50 }, true);
    useOfflineQueueStore.getState().enqueue({
      sessionId: '10',
      locationId: '4',
      items: [{ menuItemId: '1', name: 'Latte', quantity: 2, unitPrice: 4 }],
    });
    useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1, expected: 1, variance: 0 });
    render(<OfflineQueueScreen />);

    await screen.findByText('Cash entries to review');
    fireEvent.click(screen.getByRole('button', { name: 'Clear sales' }));
    const dialog = within(screen.getByRole('dialog'));
    expect(dialog.getByText('1 sale, $8.00')).toBeTruthy();
    expect(dialog.getByText(/Cash entries and session closes stay in the queue/)).toBeTruthy();
    expect(dialog.queryByText('$12.50')).toBeNull();
    expect(dialog.queryByText('$50.00')).toBeNull();
    expect(dialog.queryByText('1 session close')).toBeNull();
    expect(cash.getState().queue).toHaveLength(2);

    fireEvent.click(dialog.getByRole('button', { name: 'Discard' }));
    expect(cash.getState().queue).toMatchObject([
      { status: 'pending', retries: 0, payload: { client_entry_id: 'entry-01' } },
      { status: 'failed', payload: { client_entry_id: 'entry-02' } },
    ]);
    expect(useOfflineQueueStore.getState().queue).toHaveLength(0);
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'Clear sales' }).hasAttribute('disabled')).toBe(true);
  });

  it('keeps protected closes out of bulk clear and hides variance and server details', () => {
    const close = useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 89, expected: 11, variance: 78 });
    useSessionCloseQueueStore.getState().markFailed(close.id, 'Recorded 11, received 89');
    signIn('8', 'Fadi');
    render(<OfflineQueueScreen />);
    expect(screen.getByRole('button', { name: 'Clear sales' }).hasAttribute('disabled')).toBe(true);
    expect(screen.queryByText(/Recorded 11|78.00/)).toBeNull();
  });

  it('says what a close waits for, and sends it without that only after asking', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(500, 'Internal error');
    };
    queue({ client_entry_id: 'entry-01' }, false);
    useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1, expected: 1, variance: 0 });
    render(<OfflineQueueScreen />);

    const reason = screen.getByText('Not closed yet: 1 sale or cash entry of this session has to be sent first.');
    const retry = within(reason.closest('li') as HTMLElement).getByRole('button', { name: 'Retry' });
    fireEvent.click(retry);
    expect(within(await screen.findByRole('dialog')).getByText('Close with 1 unsent entry?')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(server.closes).toHaveLength(0);

    fireEvent.click(retry);
    fireEvent.click(await screen.findByRole('button', { name: 'Close anyway' }));
    await waitFor(() => expect(server.closes).toHaveLength(1));
    expect(cash.getState().queue).toMatchObject([{ status: 'pending' }]);
  });

  it('says why a close is not sent past a sale with no answer, and closes when its Retry is pressed', async () => {
    const sale = useOfflineQueueStore.getState().enqueue({ sessionId: '10', items: [] });
    useOfflineQueueStore.getState().markFailed(sale.id, 'Failed to fetch', true);
    useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1, expected: 1, variance: 0 });
    render(<OfflineQueueScreen />);

    const reason = screen.getByText(/the server did not confirm 1 sale of this session/);
    fireEvent.click(within(reason.closest('li') as HTMLElement).getByRole('button', { name: 'Retry' }));

    await waitFor(() => expect(server.closes).toHaveLength(1));
    expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
  });

  it('gives no such reason for a sale the server refused', () => {
    const sale = useOfflineQueueStore.getState().enqueue({ sessionId: '10', items: [] });
    useOfflineQueueStore.getState().markFailed(sale.id, 'Product not found');
    useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1, expected: 1, variance: 0 });
    render(<OfflineQueueScreen />);
    expect(screen.queryByText(/did not confirm 1 sale/)).toBeNull();
  });

  it('does not say the queue is synced while something is left', async () => {
    server.before = (call) => {
      if (call === 'entry') throw droppedConnection();
    };
    queue({ client_entry_id: 'entry-01' }, false);
    render(<OfflineQueueScreen />);
    await screen.findByText('Cash movement · paid out');
    fireEvent.click(screen.getByRole('button', { name: 'Sync All' }));
    await waitFor(() =>
      expect(toastMock.warning).toHaveBeenCalledWith('Sent 0. Not sent: 1. Check the entries below.')
    );
    expect(toastMock.success).not.toHaveBeenCalled();
  });
});

describe('cash access in recovery', () => {
  it.each(['blind', 'denied'])('keeps only a neutral count after a %s read', async (mode) => {
    queue({ client_entry_id: 'previous-1', amount: 987, reason: 'private reason', note: 'private note' }, false);
    queue({ client_entry_id: 'previous-2', amount: 654 }, true);
    const currencies = vi.fn(async () => {
      if (mode === 'denied') throw apiError(403, 'Forbidden');
      return { baseCurrency: { currency: 'USD', minorUnits: 2 }, otherCurrencies: [] };
    });
    Object.assign(fakeTillClient(), { getSessionCountCurrencies: currencies });
    vi.spyOn(fakeTillClient(), 'getSessionCash').mockRejectedValue(new ApiError(403, 'Forbidden'));
    render(<OfflineQueueScreen />);
    expect(screen.queryByText(/987|654|private|Rana|Failed to fetch/)).toBeNull();
    await waitFor(() => expect(currencies).toHaveBeenCalledOnce());
    expect(screen.getByText(/Hidden cash entries.*2/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Retry|Send/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Sync All' })).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Clear sales' })).toHaveProperty('disabled', true);
    expect(cash.getState().queue).toHaveLength(2);
  });

  it('withdraws prior PIN details before the next read', async () => {
    queue({ client_entry_id: 'previous-1', amount: 987, note: 'private note' }, false);
    queue({ client_entry_id: 'previous-2', amount: 654 }, true);
    render(<OfflineQueueScreen />);
    await screen.findByText('private note');
    expect(screen.getByRole('button', { name: 'Clear sales' })).toHaveProperty('disabled', true);
    act(() => signIn('8', 'Fadi'));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByText(/987|654|private|Rana|Failed to fetch/)).toBeNull();
    expect(screen.getByText(/Hidden cash entries.*2/)).toBeTruthy();
    expect(cash.getState().queue).toHaveLength(2);
  });

  it('revokes visible details after another tab removes access', async () => {
    queue({ client_entry_id: 'previous-1', note: 'private note' }, false);
    render(<OfflineQueueScreen />);
    await screen.findByText('private note');
    expect(screen.getByRole('button', { name: 'Clear sales' })).toHaveProperty('disabled', true);
    const scope = activeCloseScope();
    if (!scope) throw new Error('Missing PIN fixture');
    rememberCashAccess(scope);
    fireEvent(window, new StorageEvent('storage', { key: 'pos-drawer-cash-access:101:1' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByText(/private/)).toBeNull();
    expect(cash.getState().queue).toHaveLength(1);
  });
});

it('keeps authorized row actions while guarding mixed business and branch rows from bulk actions', async () => {
  queue({ client_entry_id: 'visible-entry', amount: 123 }, true);
  const foreign = queue({ client_entry_id: 'unrelated-entry', amount: 456, note: 'foreign note' }, false);
  queue({ client_entry_id: 'other-branch', branch_id: 5, amount: 789 }, true);
  cash.setState(({ queue }) => ({
    queue: queue.map(q => q.id === foreign.id ? { ...q, businessId: '202' } : q),
  }));
  render(<OfflineQueueScreen />);
  await screen.findByText('$123.00');
  expect(screen.queryByText(/456|789|foreign note/)).toBeNull();
  expect(screen.getByText(/Hidden cash entries.*2/)).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Clear sales' })).toHaveProperty('disabled', true);
  expect(screen.getByRole('button', { name: 'Sync All' })).toHaveProperty('disabled', true);
  fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(server.entries.map(e => e.clientEntryId)).toEqual(['visible-entry']));
  expect(cash.getState().queue).toHaveLength(2);
});

it('hides previous details during revalidation and keeps them hidden on a later offline read', async () => {
  queue({ client_entry_id: 'existing-entry', note: 'private note' }, false);
  render(<OfflineQueueScreen />);
  await screen.findByText('private note');
  let refuse!: () => void;
  const request = vi.spyOn(fakeTillClient(), 'getSessionCash').mockImplementationOnce(
    () => new Promise((_, reject) => { refuse = () => reject(new ApiError(403, 'Forbidden')); })
  );
  fireEvent(window, new Event('focus'));
  expect(screen.queryByText('private note')).toBeNull();
  await waitFor(() => expect(request).toHaveBeenCalledOnce());
  await act(async () => refuse());
  act(() => useOfflineQueueStore.setState({ online: false }));
  expect(screen.queryByText('private note')).toBeNull();
  expect(screen.getByText(/Hidden cash entries.*1/)).toBeTruthy();
});

it('does not discard an unseen order or any reviewed cash after another tab adds a sale', async () => {
  queue({ client_entry_id: 'visible-entry', amount: 123 }, true);
  const order = useOfflineQueueStore.getState().enqueue({ sessionId: '10', items: [] });
  render(<OfflineQueueScreen />);
  await screen.findByText('$123.00');
  fireEvent.click(screen.getByRole('button', { name: 'Clear sales' }));
  const newer = { ...order, id: 'newer-sale', order: { ...order.order, notes: 'Other tab' } };
  localStorage.setItem('pos-offline-queue:101:queue:newer-sale', JSON.stringify(newer));
  fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
  expect(useOfflineQueueStore.getState().latest().map(row => row.id).sort()).toEqual([order.id, newer.id].sort());
  expect(cash.getState().latest()).toHaveLength(1);
});

it('syncs an eligible sale while a different drawer has a held cash entry', async () => {
  const legacy = queue({ session_id: 11, amount: 941, reason: 'Private' }, true);
  useOfflineQueueStore.getState().enqueue({
    sessionId: '10', locationId: '4', notes: 'Eligible sale',
    items: [{ menuItemId: '1', quantity: 1, unitPrice: 8 }],
  });
  render(<OfflineQueueScreen />);
  const sync = screen.getByRole('button', { name: 'Sync All' });
  expect(sync).toHaveProperty('disabled', false);
  expect(screen.queryByText(/941|Private/)).toBeNull();
  fireEvent.click(sync);
  await waitFor(() => expect(useOfflineQueueStore.getState().latest()).toEqual([]));
  expect(server.orders).toEqual(['Eligible sale']);
  expect(server.log.filter(call => call === 'charge')).toHaveLength(1);
  expect(server.entries).toHaveLength(0);
  expect(cash.getState().latest()).toMatchObject([{ id: legacy.id, status: 'failed', retries: 0 }]);
});
