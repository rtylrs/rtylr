import React from 'react';
import { signInForClose } from './closeTestIdentity';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  apiError,
  droppedConnection,
  fakeTillClient,
  resetServer,
  server,
  TEST_SESSION_ID,
  TEST_STAFF_ID,
} from '../../test/fakeTillServer';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useUserStore } from '../../shared/stores/userStore';
import CloseSessionScreen from './index';

const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (await import('../../test/fakeTillServer')).fakeTillClient,
}));
vi.mock('react-router-dom', () => ({ useNavigate: () => vi.fn() }));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../day-summary/useDaySummary', () => ({ useDaySummary: () => ({ summary: null }) }));

const cash = useCashMovementQueueStore;

const queueExpense = (clientEntryId: string | null = 'expense-50') =>
  cash.getState().enqueue({
    action: 'paid_out',
    payload: {
      branch_id: 4,
      session_id: TEST_SESSION_ID,
      employee_id: 8,
      amount: 50,
      currency: 'USD',
      ...(clientEntryId ? { client_entry_id: clientEntryId } : {}),
    },
  });

const expected = async (): Promise<string | null | undefined> =>
  (await screen.findByText('Expected cash in drawer')).nextElementSibling?.textContent;

const count = (amount: string) =>
  fireEvent.change(screen.getByRole('spinbutton'), { target: { value: amount } });

const pressClose = () => fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));

beforeEach(() => {
  vi.clearAllMocks();
  resetServer();
  clearTestBusinessToken();
  signInForClose(TEST_SESSION_ID, '8', Number(TEST_STAFF_ID));
  Object.assign(fakeTillClient(), {
    getCurrentSession: async () => {
      server.before('sessions', '');
      return server.open
        ? { hasOpenSession: true, session: { id: String(TEST_SESSION_ID), locationId: '4' } }
        : { hasOpenSession: false };
    },
  });
  cash.setState({ queue: [] });
  useOfflineQueueStore.setState({ queue: [], online: true });
  useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
  useUserStore.setState({ userId: TEST_STAFF_ID });
  useRegisterSessionStore.getState().setActiveSession({ id: TEST_SESSION_ID, openingFloat: 200 });
  useCashDrawerStore.setState({ sessionId: TEST_SESSION_ID, openingFloat: 200, movements: [], opened: true });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  clearTestBusinessToken();
});

describe('closing with entries that were not sent', () => {
  it('sends a waiting expense first and shows the new figure before the cashier confirms', async () => {
    queueExpense();
    render(<CloseSessionScreen />);

    expect(screen.queryByText('$200.00')).toBeNull();
    expect(await expected()).toBe('$150.00');
    expect(server.closes).toHaveLength(0);

    count('150');
    pressClose();
    await waitFor(() => expect(server.closes).toHaveLength(1));
    expect(server.entries).toHaveLength(1);
  });

  it('says how many are not sent, and closes only on "Close anyway"', async () => {
    server.before = (call) => {
      if (call === 'entry') throw droppedConnection();
    };
    queueExpense();
    render(<CloseSessionScreen />);

    expect(await expected()).toBe('$200.00');
    expect(screen.getByText(/1 sale or cash entry of this session is not sent yet/)).toBeTruthy();

    count('150');
    pressClose();
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('Close with 1 unsent entry?')).toBeTruthy();
    expect(server.closes).toHaveLength(0);

    fireEvent.click(within(dialog).getByRole('button', { name: 'Close anyway' }));
    await waitFor(() => expect(server.closes).toHaveLength(1));
    await waitFor(() => expect(toastMock.success).toHaveBeenCalledWith('Session closed'));
    expect(useRegisterSessionStore.getState().status).toBe('none');
    expect(toastMock.info).not.toHaveBeenCalled();
  });

  it('sends every waiting sale before closing once the server is back', async () => {
    let down = true;
    server.before = () => {
      if (down) throw droppedConnection();
    };
    const sales = ['first', 'second', 'third'].map((notes) =>
      useOfflineQueueStore.getState().enqueue({ sessionId: String(TEST_SESSION_ID), items: [], notes })
    );
    render(<CloseSessionScreen />);
    expect(await screen.findByText('3 pending sync')).toBeTruthy();
    expect(server.log).toEqual([]);
    expect(useOfflineQueueStore.getState().queue.map((sale) => sale.status)).toEqual(sales.map(() => 'pending'));

    down = false;
    fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));
    await expected();
    count('200');
    pressClose();
    await waitFor(() => expect(server.closes).toHaveLength(1));
    expect(server.orders).toEqual(['first', 'second', 'third']);
    expect(server.log.slice(-1)).toEqual(['close:10']);
  });

  it('keeps the count as typed while it sends before closing', async () => {
    let down = true;
    server.before = () => {
      if (down) throw droppedConnection();
    };
    useOfflineQueueStore.getState().enqueue({ sessionId: String(TEST_SESSION_ID), items: [] });
    render(<CloseSessionScreen />);
    await screen.findByText('1 pending sync');

    down = false;
    fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));
    await expected();
    count('200');
    pressClose();
    expect(screen.getByRole('spinbutton')).toHaveProperty('disabled', true);
    await waitFor(() => expect(server.closes).toMatchObject([{ closingFloat: 200 }]));
    await waitFor(() => expect(useRegisterSessionStore.getState().status).toBe('none'));
    expect(screen.queryByDisplayValue('200')).toBeNull();
  });

  it('asks before it closes without a sale that got no answer', async () => {
    server.before = (call, name) => {
      if (call === 'order' && name === 'first') throw droppedConnection();
    };
    for (const notes of ['first', 'second']) {
      useOfflineQueueStore.getState().enqueue({ sessionId: String(TEST_SESSION_ID), items: [], notes });
    }
    render(<CloseSessionScreen />);
    expect(await screen.findByText(/2 sales or cash entries of this session are not sent yet/)).toBeTruthy();
    count('200');
    pressClose();
    expect(within(await screen.findByRole('dialog')).getByText('Close with 1 unsent entry?')).toBeTruthy();
    expect(server.orders).toEqual(['second']);
    expect(server.closes).toHaveLength(0);
  });

  it('shows new figures instead of closing when the entry goes through on the second try', async () => {
    let down = true;
    server.before = (call) => {
      if (call === 'entry' && down) throw droppedConnection();
    };
    queueExpense();
    render(<CloseSessionScreen />);
    expect(await expected()).toBe('$200.00');

    down = false;
    count('150');
    pressClose();

    await waitFor(async () => expect(await expected()).toBe('$150.00'));
    expect(toastMock.info).toHaveBeenCalledWith('The expected cash changed. Check it, then close again.');
    expect(server.closes).toHaveLength(0);

    pressClose();
    await waitFor(() => expect(server.closes).toHaveLength(1));
  });

  it('reads the figures again when the till sends the entry in the background', async () => {
    server.before = (call) => {
      if (call === 'entry') throw droppedConnection();
    };
    const queued = queueExpense();
    render(<CloseSessionScreen />);
    expect(await expected()).toBe('$200.00');

    server.openingCash = 150;
    cash.getState().markSynced(queued.id);

    await waitFor(async () => expect(await expected()).toBe('$150.00'));
    expect(screen.queryByText(/not sent yet/)).toBeNull();
  });

  it('offers to send a failed entry of this session, and never sends it by itself', async () => {
    const queued = queueExpense();
    cash.getState().markFailed(queued.id, 'Failed to fetch');
    render(<CloseSessionScreen />);

    expect(await expected()).toBe('$200.00');
    expect(server.entries).toHaveLength(0);

    fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(async () => expect(await expected()).toBe('$150.00'));
  });

  it('keeps a neutral discrepancy when the session turns out to be closed with another one', async () => {
    render(<CloseSessionScreen />);
    await expected();
    count('180');
    vi.spyOn(fakeTillClient(), 'closeSession').mockResolvedValueOnce({
      counts: [{ currency: 'USD', expected: 200, counted: 90 }],
    });
    pressClose();
    await waitFor(() =>
      expect(useSessionCloseQueueStore.getState().receipts).toMatchObject([
        { kind: 'difference', scope: { userId: '8', locationId: 4 } },
      ])
    );
  });

  it('closes at once when nothing waits', async () => {
    render(<CloseSessionScreen />);
    expect(await expected()).toBe('$200.00');
    count('200');
    pressClose();
    await waitFor(() => expect(server.closes).toHaveLength(1));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('keeps the close waiting behind an unsent entry when the close itself cannot be sent', async () => {
    server.before = (call) => {
      if (call === 'entry') throw droppedConnection();
      if (call === 'close') throw apiError(503, 'Unavailable');
    };
    queueExpense();
    render(<CloseSessionScreen />);
    expect(await expected()).toBe('$200.00');
    count('150');
    pressClose();
    fireEvent.click(await screen.findByRole('button', { name: 'Close anyway' }));
    await waitFor(() => expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1));
    expect(useSessionCloseQueueStore.getState().queue[0]).toMatchObject({
      status: 'pending',
      payload: { sessionId: TEST_SESSION_ID, closingFloat: 150 },
    });
  });
});

it('keeps unkeyed cash private and explains the hold instead of offering Close anyway', async () => {
  const legacy = queueExpense(null);
  render(<CloseSessionScreen />);
  await expected();
  expect(screen.getByText(/A manager must review/)).toBeTruthy();
  expect(screen.queryByText('Cash entries to review')).toBeNull();
  expect(screen.getByRole('button', { name: 'Close Session' })).toHaveProperty('disabled', true);
  expect(screen.queryByRole('button', { name: 'Close anyway' })).toBeNull();
  expect(cash.getState().latest()).toMatchObject([{ id: legacy.id }]);
  expect(server.entries).toHaveLength(0);
  expect(server.closes).toHaveLength(0);
});
