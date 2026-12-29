import DaySummaryScreen from '../day-summary';
import CloseSessionScreen from '../close-session';
import {
  hydratePosBusinessStores,
  hydratePosLocationStores,
  resetPosHydrationStateForTests,
} from '../../shared/services/storage/tenantHydration';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({
  getCurrentSession: vi.fn(),
  openSession: vi.fn(),
  boundCloseSession: vi.fn(),
  listSessions: async () => ({
    sessions: [{ id: '42', staffId: '7', locationId: '4', status: 'open' }],
  }),
  getSessionCash: vi.fn(),
  daySummary: async () => ({ totalSales: 12 }),
}));
const route = vi.hoisted(() => ({ pathname: '/' }));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => api,
}));
vi.mock('react-router-dom', () => ({
  useNavigate: () => vi.fn(),
  useLocation: () => ({ pathname: route.pathname }),
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn(), dismiss: vi.fn() } }));

import { resolveOpenSessionId } from '../close-session/closeSessionWorkflow';
import { withPersistenceSuppressed } from '../../shared/services/storage/posTenantStorage';
import { forgetDrawer, rememberDrawer, rememberCashAccess } from './drawerAccess';
import RegisterSessionGate from './RegisterSessionGate';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useQueueWarningStore } from '../../shared/stores/queueWarningStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { signInForClose } from '../close-session/closeTestIdentity';
import { useUserStore } from '../../shared/stores/userStore';

const renderGate = () =>
  render(
    <RegisterSessionGate>
      <div>POS screen</div>
    </RegisterSessionGate>
  );

beforeEach(() => {
  localStorage.clear();
  resetPosHydrationStateForTests();
  useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
  api.getCurrentSession.mockReset();
  api.openSession.mockReset();
  api.boundCloseSession.mockReset();
  api.getSessionCash.mockReset().mockResolvedValue({ cash: { currency: 'USD', expectedCash: 12 } });
  route.pathname = '/';
  signInForClose(42, '8', 7);
  useCashDrawerStore.setState({
    sessionId: null,
    opened: false,
    movements: [],
    scope: undefined,
    openedAt: undefined,
    cashReadable: false,
  });
  useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
});

afterEach(() => {
  cleanup();
  useQueueWarningStore.setState({ notStored: {} });
});

describe('RegisterSessionGate', () => {
  it('shows the POS when the staff member already has an open session', async () => {
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });

    renderGate();

    expect(await screen.findByText('POS screen')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Open register' })).toBeNull();
    expect(useCashDrawerStore.getState().openingFloat).toBeNull();
    expect(useCashDrawerStore.getState().expectedCash()).toBeNull();
  });

  it('asks for an opening float, opens the session and then shows the POS', async () => {
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: false,
    });
    api.openSession.mockResolvedValue({ sessionId: '43' });

    renderGate();

    const submit = await screen.findByRole('button', { name: 'Open register' });
    expect(screen.queryByText('POS screen')).toBeNull();

    fireEvent.change(screen.getByLabelText('Opening float'), { target: { value: '75' } });
    fireEvent.click(submit);

    expect(await screen.findByText('POS screen')).toBeTruthy();
    expect(api.openSession).toHaveBeenCalledWith({
      locationId: '4',
      staffId: '7',
      openingFloat: 75,
    });
    expect(useCashDrawerStore.getState().openingFloat).toBe(75);
  });

  it('warns above the open step about what is not stored', async () => {
    api.getCurrentSession.mockResolvedValue({ hasOpenSession: false });
    renderGate();
    await screen.findByRole('button', { name: 'Open register' });
    expect(screen.queryByRole('alert')).toBeNull();
    act(() => useQueueWarningStore.setState({ notStored: { orders: ['oq_1'] } }));
    expect((await screen.findByRole('alert')).textContent).toContain('Not saved on this device');
  });

  it('keeps the cashier on the open step with a message when opening fails', async () => {
    api.getCurrentSession.mockResolvedValue({ hasOpenSession: false });
    api.openSession.mockRejectedValue(new TypeError('Failed to fetch'));

    renderGate();

    fireEvent.click(await screen.findByRole('button', { name: 'Open register' }));

    expect((await screen.findByRole('alert')).textContent).toBe(
      'Could not open the register. Check your connection and try again.'
    );
    expect(screen.queryByText('POS screen')).toBeNull();
  });

  it('blocks trading when offline without trusted drawer evidence', async () => {
    api.getCurrentSession.mockRejectedValue(new TypeError('Failed to fetch'));

    renderGate();

    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.queryByText('POS screen')).toBeNull();
  });

  it.each([{}, { hasOpenSession: true, session: { id: '9', locationId: '7' } }])(
    'blocks malformed or mismatched discovery %j',
    async (response) => {
      api.getCurrentSession.mockResolvedValue(response);
      renderGate();
      expect(await screen.findByRole('alert')).toBeTruthy();
      expect(useRegisterSessionStore.getState().status).toBe('unknown');
    }
  );

  it('keeps only the latest check across a device account change', async () => {
    let respond!: (response: unknown) => void;
    api.getCurrentSession
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            respond = resolve;
          })
      )
      .mockResolvedValue({ hasOpenSession: false });
    renderGate();
    await waitFor(() => expect(api.getCurrentSession).toHaveBeenCalledOnce());
    act(() => {
      signInForClose(24, '8', 9);
      useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
    });
    await screen.findByRole('button', { name: 'Open register' });
    await act(async () => respond({ hasOpenSession: true, session: { id: '42', locationId: '4' } }));
    expect(useRegisterSessionStore.getState().activeSession).toBeNull();
    expect(useUserStore.getState().userId).toBe('9');
  });

  it('preserves a matching legacy drawer after an authoritative lookup without assuming cash access', async () => {
    await hydratePosBusinessStores('101');
    signInForClose(42, '8', 7);
    await hydratePosLocationStores('101', 4);
    const movements = [{ id: 'm1', type: 'sale' as const, amount: 3, at: '2026-10-12T12:00:00Z' }];
    useCashDrawerStore.setState({ sessionId: 42, opened: true, openingFloat: 56, movements });
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    renderGate();
    await screen.findByText('POS screen');
    expect(useCashDrawerStore.getState()).toMatchObject({
      sessionId: 42,
      openingFloat: 56,
      movements,
      cashReadable: false,
      scope: { sessionId: 42, accountId: '7' },
    });
  });

  it('blocks a foreign reservation even if the close form is mounted', async () => {
    route.pathname = '/close-session';
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    renderGate();
    await screen.findByText('POS screen');
    act(() => {
      useSessionCloseQueueStore
        .getState()
        .enqueue({ sessionId: 42, closingFloat: 12, expected: 12, variance: 0 });
    });
    expect(screen.queryByText('POS screen')).toBeNull();
  });

  it('keeps the submitting form mounted through its own reservation', async () => {
    route.pathname = '/close-session';
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    let accept!: () => void;
    api.boundCloseSession.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          accept = () => resolve({ message: 'Session closed successfully', replayed: false });
        })
    );
    render(
      <RegisterSessionGate>
        <CloseSessionScreen />
      </RegisterSessionGate>
    );
    await screen.findByText('Expected cash in drawer');
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '12' } });
    fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));
    await waitFor(() => expect(api.boundCloseSession).toHaveBeenCalledOnce());
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
    act(() => {
      window.dispatchEvent(new Event('focus'));
    });
    expect(screen.getByDisplayValue('12')).toBeTruthy();
    await act(async () => accept());
    await waitFor(() => expect(useRegisterSessionStore.getState().status).toBe('none'));
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(0);
  });

  it.each([4, 5])(
    'retains drawer 43 offline while a close for drawer 42 in location %i waits',
    async (locationId) => {
      api.getCurrentSession
        .mockResolvedValueOnce({ hasOpenSession: true, session: { id: '43', locationId: '4' } })
        .mockRejectedValue(new TypeError('Failed to fetch'));
      const view = renderGate();
      await screen.findByText('POS screen');
      view.unmount();
      const scope = useCashDrawerStore.getState().scope;
      if (!scope || scope.kind !== 'pin') throw new Error('Missing verified drawer');
      useSessionCloseQueueStore.getState().enqueue(
        {
          sessionId: 42,
          closingFloat: 12,
          expected: 12,
          variance: 0,
        },
        { reservation: { ...scope, locationId, sessionId: 42 }, locationId }
      );
      useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
      renderGate();
      await screen.findByText('POS screen');
      expect(useRegisterSessionStore.getState().activeSession?.id).toBe(43);
      expect(useCashDrawerStore.getState().opened).toBe(true);
    }
  );

  function revokeCash() {
    const scope = useCashDrawerStore.getState().scope;
    if (!scope) throw new Error('Missing verified drawer');
    rememberCashAccess(scope);
    act(() => {
      window.dispatchEvent(new StorageEvent('storage', { key: 'pos-drawer-cash-access:101:7' }));
    });
  }

  it('removes cash from a mounted Day Summary while keeping business totals and trading access', async () => {
    route.pathname = '/day-summary';
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    render(
      <RegisterSessionGate>
        <DaySummaryScreen />
      </RegisterSessionGate>
    );
    await screen.findByText('Expected cash, this register');
    revokeCash();
    expect(screen.queryByText('Expected cash, this register')).toBeNull();
    expect(screen.queryByText('Opening float')).toBeNull();
    expect(screen.getByText('Gross sales')).toBeTruthy();
    await expect(resolveOpenSessionId()).resolves.toBe(42);
  });

  it('dismisses a zero confirmation on a cash-only event without dropping the typed count', async () => {
    route.pathname = '/close-session';
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    render(
      <RegisterSessionGate>
        <CloseSessionScreen />
      </RegisterSessionGate>
    );
    await screen.findByText('Expected cash in drawer');
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '0' } });
    fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));
    await screen.findByRole('dialog');
    revokeCash();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByText('Expected cash in drawer')).toBeNull();
    expect(screen.queryByText(/Variance:/)).toBeNull();
    expect(screen.getByDisplayValue('0')).toBeTruthy();
    expect(screen.queryByText('Gross sales')).toBeNull();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Close Session' })).toHaveProperty('disabled', true);
    expect(api.boundCloseSession).not.toHaveBeenCalled();
    await expect(resolveOpenSessionId()).resolves.toBe(42);
  });

  it('discards an in-flight cash verification if another tab withdraws access', async () => {
    route.pathname = '/close-session';
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    render(
      <RegisterSessionGate>
        <CloseSessionScreen />
      </RegisterSessionGate>
    );
    await screen.findByText('Expected cash in drawer');
    let answer!: () => void;
    api.getSessionCash.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = () => resolve({ cash: { currency: 'USD', expectedCash: 12 } });
        })
    );
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '12' } });
    fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));
    await waitFor(() => expect(api.getSessionCash).toHaveBeenCalledTimes(2));
    revokeCash();
    await act(async () => answer());
    expect(screen.getByDisplayValue('12')).toBeTruthy();
    expect(screen.queryByText('Expected cash in drawer')).toBeNull();
    expect(useCashDrawerStore.getState().cashReadable).toBe(false);
    expect(api.boundCloseSession).not.toHaveBeenCalled();
  });

  it.each(['access', 'cash-access'])(
    'does not persist stale drawer 42 over drawer 43 while processing a %s change',
    async (change) => {
      await hydratePosBusinessStores('101');
      signInForClose(42, '8', 7);
      await hydratePosLocationStores('101', 4);
      api.getCurrentSession.mockResolvedValue({
        hasOpenSession: true,
        session: { id: '42', locationId: '4' },
      });
      renderGate();
      await screen.findByText('POS screen');
      const stale = useCashDrawerStore.getState();
      if (!stale.scope) throw new Error('Missing drawer scope');
      const updated = { ...stale.scope, sessionId: 43 };
      const movement = { id: 'm43', type: 'sale' as const, amount: 6, at: '2026-12-15T08:00:00Z' };
      rememberDrawer(updated);
      rememberCashAccess(updated, 'KWD');
      useCashDrawerStore.setState({
        sessionId: 43,
        scope: updated,
        openingFloat: 89,
        movements: [movement],
        opened: true,
        cashReadable: true,
      });
      withPersistenceSuppressed(() => useCashDrawerStore.setState({ ...stale, cashReadable: true }));
      act(() => {
        window.dispatchEvent(new StorageEvent('storage', { key: 'pos-drawer-' + change + ':101:7' }));
      });
      expect(useCashDrawerStore.getState()).toMatchObject({
        sessionId: 42,
        opened: change === 'cash-access',
        cashReadable: false,
      });
      if (change === 'access') expect(useRegisterSessionStore.getState().status).toBe('unknown');
      await act(async () => {
        await useCashDrawerStore.persist.rehydrate();
      });
      expect(useCashDrawerStore.getState()).toMatchObject({
        sessionId: 43,
        scope: updated,
        openingFloat: 89,
        movements: [movement],
        opened: true,
        cashReadable: true,
      });
    }
  );

  it('withdraws a live drawer when another tab revokes its scoped access', async () => {
    api.getCurrentSession.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4' },
    });
    renderGate();
    await screen.findByText('POS screen');
    forgetDrawer(useCashDrawerStore.getState().scope);
    act(() => {
      window.dispatchEvent(new StorageEvent('storage', { key: 'pos-drawer-access:101:7' }));
    });
    expect(screen.queryByText('POS screen')).toBeNull();
    expect(useRegisterSessionStore.getState().status).toBe('unknown');
  });

  it('does not revive refused access after a stale tab rewrites its old drawer', async () => {
    api.getCurrentSession
      .mockResolvedValueOnce({ hasOpenSession: true, session: { id: '42', locationId: '4' } })
      .mockRejectedValueOnce(Object.assign(new Error('Forbidden'), { statusCode: 403 }))
      .mockRejectedValue(new TypeError('Failed to fetch'));
    const view = renderGate();
    await screen.findByText('POS screen');
    const stale = useCashDrawerStore.getState();
    await act(async () => {
      await expect(resolveOpenSessionId()).rejects.toThrow();
    });
    expect(screen.queryByText('POS screen')).toBeNull();
    expect(useCashDrawerStore.getState()).toMatchObject({
      opened: false,
      cashReadable: false,
      sessionId: 42,
    });
    view.unmount();
    useCashDrawerStore.setState(stale);
    useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
    renderGate();
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.queryByText('POS screen')).toBeNull();
  });

  it('ignores a stale refusal after the gate verified the same drawer again', async () => {
    let deny!: (reason: unknown) => void;
    api.getCurrentSession
      .mockResolvedValueOnce({ hasOpenSession: true, session: { id: '42', locationId: '4' } })
      .mockImplementationOnce(
        () =>
          new Promise((_, reject) => {
            deny = reject;
          })
      )
      .mockResolvedValue({ hasOpenSession: true, session: { id: '42', locationId: '4' } });
    renderGate();
    await screen.findByText('POS screen');
    const pending = resolveOpenSessionId();
    await act(async () => {
      window.dispatchEvent(new Event('focus'));
    });
    await act(async () => {
      deny(Object.assign(new Error('Forbidden'), { statusCode: 403 }));
      await expect(pending).rejects.toThrow();
    });
    expect(screen.getByText('POS screen')).toBeTruthy();
    expect(useCashDrawerStore.getState().opened).toBe(true);
  });

  it('does not reuse a drawer offline after a close resolves in another tab', async () => {
    api.getCurrentSession
      .mockResolvedValueOnce({ hasOpenSession: true, session: { id: '42', locationId: '4' } })
      .mockRejectedValue(new TypeError('Failed to fetch'));
    renderGate();
    await screen.findByText('POS screen');
    const queue = useSessionCloseQueueStore.getState();
    act(() => {
      queue.enqueue({ sessionId: 42, closingFloat: 20, expected: 20, variance: 0 });
    });
    await screen.findByRole('alert');
    act(() => queue.clear());
    await waitFor(() => expect(api.getCurrentSession).toHaveBeenCalledTimes(2));
    expect(screen.queryByText('POS screen')).toBeNull();
    expect(useRegisterSessionStore.getState().status).toBe('unknown');
  });

  it('recovers only the verified drawer offline and preserves its float and opening time', async () => {
    api.getCurrentSession
      .mockResolvedValueOnce({ hasOpenSession: false })
      .mockRejectedValue(new TypeError('Failed to fetch'));
    api.openSession.mockResolvedValue({ sessionId: '42' });
    const view = renderGate();
    fireEvent.change(await screen.findByLabelText('Opening float'), { target: { value: '44' } });
    fireEvent.click(screen.getByRole('button', { name: 'Open register' }));
    await screen.findByText('POS screen');
    const active = useRegisterSessionStore.getState().activeSession;
    expect(active?.openedAt).toBeTruthy();
    view.unmount();
    useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
    renderGate();
    await screen.findByText('POS screen');
    expect(useRegisterSessionStore.getState().activeSession).toEqual(active);
  });

  it.each(['/offline', '/orders', '/history', '/receipts', '/day-summary'])(
    'keeps %s available on denied discovery',
    async (path) => {
      route.pathname = path;
      api.getCurrentSession.mockRejectedValue(
        Object.assign(new Error('Forbidden'), { statusCode: 403 })
      );
      renderGate();
      expect(await screen.findByText('POS screen')).toBeTruthy();
    }
  );

  it('leaves the day summary readable after the session is closed', async () => {
    route.pathname = '/day-summary';
    api.getCurrentSession.mockResolvedValue({ hasOpenSession: false });

    renderGate();

    expect(await screen.findByText('POS screen')).toBeTruthy();
    await waitFor(() => expect(useRegisterSessionStore.getState().status).toBe('none'));
  });
});
