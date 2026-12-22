import { signInForClose } from '../close-session/closeTestIdentity';
import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { apiError, droppedConnection, resetServer, server } from '../../test/fakeTillServer';
import { switchLanguage } from '../../test/i18n';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { useCashMovementQueueStore, type CashMovementPayload } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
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

const notice = () => screen.getByRole('region', { name: 'Cash entries that were not sent' });

beforeEach(() => {
  vi.clearAllMocks();
  resetServer();
  clearTestBusinessToken();
  signInForClose(10, '7');
  cash.setState({ queue: [] });
  useOfflineQueueStore.setState({ queue: [], online: true });
  useSessionCloseQueueStore.setState({ queue: [] });
  signIn('7', 'Rana');
});

afterEach(() => {
  cleanup();
  useEmployeeSessionStore.setState({ employee: null });
  clearTestBusinessToken();
});

describe('cash entries that failed before', () => {
  it('shows the amount, date, type and cashier, also after someone else signs in', () => {
    queue({ client_entry_id: 'entry-1', currency: 'LBP', amount: 895000, occurred_at: '2026-12-10T08:15:00.000Z' }, true);
    signIn('8', 'Fadi');
    render(<OfflineQueueScreen />);

    const shown = within(notice());
    expect(shown.getByText('Cash movement · paid out')).toBeTruthy();
    expect(shown.getByText(/LBP\s?895,000/)).toBeTruthy();
    expect(shown.getByText(/10\/2026/)).toBeTruthy();
    expect(shown.getByText('Rana')).toBeTruthy();
  });

  it('names the cashier of an entry from an older version by number when the name is not known', () => {
    const entry = queue({ client_entry_id: 'entry-1' }, true);
    cash.setState((s) => ({ queue: s.queue.map((q) => (q.id === entry.id ? { ...q, cashierName: undefined } : q)) }));
    signIn('8', 'Fadi');
    render(<OfflineQueueScreen />);
    expect(within(notice()).getByText('Staff member 7')).toBeTruthy();
  });

  it('sends one only when its Send button is pressed', async () => {
    queue({ client_entry_id: 'entry-1' }, true);
    queue({ client_entry_id: 'entry-2' }, true);
    render(<OfflineQueueScreen />);
    expect(server.entries).toHaveLength(0);

    fireEvent.click(within(notice()).getAllByRole('button', { name: 'Send' })[0]);

    await waitFor(() => expect(cash.getState().queue).toHaveLength(1));
    expect(server.entries.map((entry) => entry.clientEntryId)).toEqual(['entry-1']);
    expect(toastMock.success).toHaveBeenCalledWith('Entry synced');
  });

  it('gives an entry without an id no Send button and says what to do instead', () => {
    queue({}, true);
    render(<OfflineQueueScreen />);
    expect(within(notice()).queryByRole('button')).toBeNull();
    expect(within(notice()).getByText(/Ask a manager to record it in Finance/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
  });

  it('turns Sync All off when only entries with their own button are left', () => {
    queue({ client_entry_id: 'entry-1' }, true);
    render(<OfflineQueueScreen />);
    expect(screen.getByRole('button', { name: 'Sync All' })).toHaveProperty('disabled', true);
  });

  it('is written in Arabic and French too', async () => {
    queue({}, true);
    await switchLanguage('ar');
    const { unmount } = render(<OfflineQueueScreen />);
    expect(screen.getByText('حركات نقدية لم تُرسل')).toBeTruthy();
    unmount();
    await switchLanguage('fr');
    render(<OfflineQueueScreen />);
    expect(screen.getByText('Mouvements d’espèces non envoyés')).toBeTruthy();
  });
});

describe('the queue screen', () => {
  it('says what Clear would lose, and deletes it only once confirmed', () => {
    queue({ client_entry_id: 'entry-1', amount: 12.5 }, false);
    queue({ client_entry_id: 'entry-2', amount: 50 }, true);
    useOfflineQueueStore.getState().enqueue({
      sessionId: '10',
      locationId: '4',
      items: [{ menuItemId: '1', name: 'Latte', quantity: 2, unitPrice: 4 }],
    });
    useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1, expected: 1, variance: 0 });
    render(<OfflineQueueScreen />);

    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    const dialog = within(screen.getByRole('dialog'));
    expect(dialog.getByText('1 sale, $8.00')).toBeTruthy();
    expect(dialog.getByText('$12.50')).toBeTruthy();
    expect(dialog.getByText('$50.00')).toBeTruthy();
    expect(dialog.queryByText('1 session close')).toBeNull();
    expect(cash.getState().queue).toHaveLength(2);

    fireEvent.click(dialog.getByRole('button', { name: 'Discard' }));
    expect(cash.getState().queue).toHaveLength(0);
    expect(useOfflineQueueStore.getState().queue).toHaveLength(0);
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'Clear' }).hasAttribute('disabled')).toBe(true);
  });

  it('keeps protected closes out of bulk clear and hides variance and server details', () => {
    const close = useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 89, expected: 11, variance: 78 });
    useSessionCloseQueueStore.getState().markFailed(close.id, 'Recorded 11, received 89');
    signIn('8', 'Fadi');
    render(<OfflineQueueScreen />);
    expect(screen.getByRole('button', { name: 'Clear' }).hasAttribute('disabled')).toBe(true);
    expect(screen.queryByText(/Recorded 11|78.00/)).toBeNull();
  });

  it('says what a close waits for, and sends it without that only after asking', async () => {
    server.before = (call) => {
      if (call === 'entry') throw apiError(500, 'Internal error');
    };
    queue({ client_entry_id: 'entry-1' }, false);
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
    queue({ client_entry_id: 'entry-1' }, false);
    render(<OfflineQueueScreen />);
    fireEvent.click(screen.getByRole('button', { name: 'Sync All' }));
    await waitFor(() =>
      expect(toastMock.warning).toHaveBeenCalledWith('Sent 0. Not sent: 1. Check the entries below.')
    );
    expect(toastMock.success).not.toHaveBeenCalled();
  });
});
