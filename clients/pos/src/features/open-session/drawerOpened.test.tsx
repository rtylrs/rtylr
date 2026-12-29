import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({
  getCurrentSession: vi.fn(),
  openSession: vi.fn(),
  listSessions: async () => ({ sessions: [] }),
  getSessionCash: async () => ({ cash: { currency: 'USD', openingFloat: 50, expectedCash: 50 } }),
  daySummary: async () => ({ totalSales: 12 }),
}));
const route = vi.hoisted(() => ({ pathname: '/' }));
const toast = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn(), dismiss: vi.fn() }));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => api,
}));
vi.mock('react-router-dom', () => ({
  useNavigate: () => vi.fn(),
  useLocation: () => ({ pathname: route.pathname }),
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ subtitle, children }: { subtitle?: string; children: React.ReactNode }) => (
    <div>
      <p>{subtitle}</p>
      {children}
    </div>
  ),
}));
vi.mock('sonner', () => ({ toast }));

import CloseSessionScreen from '../close-session';
import DaySummaryScreen from '../day-summary';
import { localDate } from '../day-summary/cashDrawerSummary';
import { signInForClose } from '../close-session/closeTestIdentity';
import { resetPosHydrationStateForTests } from '../../shared/services/storage/tenantHydration';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { switchLanguage } from '../../test/i18n';
import RegisterSessionGate from './RegisterSessionGate';

const noon = new Date();
noon.setHours(12, 0, 0, 0);
const earlier = new Date(noon);
earlier.setDate(earlier.getDate() - 4);
const today = new Date();
today.setHours(0, 0, 1, 0);
const earlierDay = localDate(earlier);

const drawer = (id: string, openedAt?: string) => ({
  hasOpenSession: true,
  session: { id, locationId: '4', ...(openedAt ? { openedAt } : {}) },
});

function signIn(accountId: number, answer: unknown) {
  api.getCurrentSession.mockResolvedValue(answer);
  signInForClose(1, '8', accountId);
  useRegisterSessionStore.setState({ status: 'unknown', activeSession: null });
}

beforeEach(() => {
  localStorage.clear();
  resetPosHydrationStateForTests();
  vi.clearAllMocks();
  route.pathname = '/';
  useCashDrawerStore.setState({
    sessionId: null,
    opened: false,
    movements: [],
    scope: undefined,
    openedAt: undefined,
    cashReadable: false,
  });
});

afterEach(cleanup);

describe('when the drawer in use was opened', () => {
  const show = (path: string, Screen: React.FC) => {
    route.pathname = path;
    render(
      <RegisterSessionGate>
        <Screen />
      </RegisterSessionGate>
    );
  };

  it.each([
    ['/day-summary', DaySummaryScreen, `Register session opened on ${earlierDay} 12:00\\sPM is still open`],
    ['/close-session', CloseSessionScreen, `This is your own drawer, open since ${earlierDay} 12:00\\sPM\\.`],
  ] as const)(
    'follows the account signed in on %s, not the drawer last used in this browser',
    async (path, Screen, warning) => {
      signIn(9, drawer('43', today.toISOString()));
      show(path, Screen);
      await waitFor(() => expect(useRegisterSessionStore.getState().activeSession?.id).toBe(43));
      expect(screen.queryByText(new RegExp(warning))).toBeNull();

      act(() => signIn(7, drawer('42', earlier.toISOString())));
      expect(await screen.findByText(new RegExp(warning))).toBeTruthy();

      act(() => signIn(9, drawer('43', today.toISOString())));
      await waitFor(() => expect(useRegisterSessionStore.getState().activeSession?.id).toBe(43));
      expect(screen.queryByText(new RegExp(warning))).toBeNull();
    }
  );

  it('shows the time too on Close Session', async () => {
    signIn(9, drawer('43', noon.toISOString()));
    show('/close-session', CloseSessionScreen);
    expect(await screen.findByText(new RegExp(`^Opened ${localDate(noon)} 12:00\\sPM$`))).toBeTruthy();
  });

  it.each([undefined, '', 'not a date'])(
    'claims no date when the server gives %j',
    async (openedAt) => {
      route.pathname = '/day-summary';
      signIn(7, drawer('42', openedAt));
      render(
        <RegisterSessionGate>
          <DaySummaryScreen />
        </RegisterSessionGate>
      );
      await waitFor(() => expect(useRegisterSessionStore.getState().activeSession?.id).toBe(42));
      expect(await screen.findByText('Gross sales')).toBeTruthy();
      expect(screen.queryByText(/opened on/i)).toBeNull();
    }
  );

  it('learns the date from an updated server without interrupting a pending order', async () => {
    route.pathname = '/day-summary';
    signIn(7, drawer('42'));
    render(
      <RegisterSessionGate>
        <DaySummaryScreen />
      </RegisterSessionGate>
    );
    await screen.findByText('Gross sales');
    const active = useRegisterSessionStore.getState().activeSession;
    api.getCurrentSession.mockResolvedValue(drawer('42', earlier.toISOString()));
    act(() => {
      window.dispatchEvent(new Event('focus'));
    });
    expect(await screen.findByText(new RegExp(`Register session opened on ${earlierDay}`))).toBeTruthy();
    expect(useRegisterSessionStore.getState().activeSession).toBe(active);
  });
});

describe('opening while a drawer is already open', () => {
  async function openWith(error: Error, found: unknown) {
    signIn(7, { hasOpenSession: false });
    render(
      <RegisterSessionGate>
        <div>POS screen</div>
      </RegisterSessionGate>
    );
    fireEvent.change(await screen.findByRole('spinbutton'), { target: { value: '63' } });
    api.openSession.mockRejectedValue(error);
    api.getCurrentSession.mockResolvedValue(found);
    fireEvent.click(document.querySelector('button[type="submit"]')!);
    await screen.findByText('POS screen');
  }
  const conflict = () => Object.assign(new Error('conflict'), { statusCode: 409 });

  it('says since when it is open and that opening again changed nothing', async () => {
    await openWith(conflict(), drawer('42', earlier.toISOString()));
    expect(toast.success).not.toHaveBeenCalled();
    expect(toast.warning).toHaveBeenCalledOnce();
    expect(toast.warning.mock.calls[0][0]).toMatch(
      new RegExp(
        `^Your drawer has been open since ${earlierDay} 12:00\\sPM\\. Opening it again changed nothing: check its opening float on Day Summary, or ask a manager, before you add cash\\.$`
      )
    );
    expect(useCashDrawerStore.getState().openingFloat).toBeNull();
  });

  it('claims no date when an older server gives none', async () => {
    await openWith(conflict(), drawer('42'));
    expect(toast.warning.mock.calls[0][0]).toBe(
      'Your drawer was already open. Opening it again changed nothing: check its opening float on Day Summary, or ask a manager, before you add cash.'
    );
  });

  it('does not say the float was dropped when only the answer was lost', async () => {
    await openWith(new TypeError('Failed to fetch'), drawer('42', noon.toISOString()));
    expect(toast.warning).not.toHaveBeenCalled();
    expect(toast.success).toHaveBeenCalledWith('Register is already open');
  });

  it.each([
    ['a lost answer', new TypeError('Failed to fetch')],
    ['a server fault after saving', Object.assign(new Error('fault'), { statusCode: 503 })],
  ])('never says the float was not used when an earlier press may have saved it: %s', async (_name, fault) => {
    signIn(7, { hasOpenSession: false });
    render(
      <RegisterSessionGate>
        <div>POS screen</div>
      </RegisterSessionGate>
    );
    fireEvent.change(await screen.findByRole('spinbutton'), { target: { value: '63' } });
    const press = () => fireEvent.click(document.querySelector('button[type="submit"]')!);
    api.openSession.mockRejectedValue(fault);
    api.getCurrentSession.mockRejectedValue(new TypeError('Failed to fetch'));
    press();
    await waitFor(() => expect(api.openSession).toHaveBeenCalledOnce());
    await waitFor(() => expect((document.querySelector('button[type="submit"]') as HTMLButtonElement).disabled).toBe(false));

    api.openSession.mockRejectedValue(conflict());
    api.getCurrentSession.mockResolvedValue(drawer('42', noon.toISOString()));
    press();
    await screen.findByText('POS screen');
    const said = [...toast.warning.mock.calls, ...toast.success.mock.calls].map(([text]) => String(text)).join(' ');
    expect(said).not.toMatch(/not used/);
    expect(said).toMatch(/check its opening float/);
  });

  it('takes the message away when the next person signs in', async () => {
    await openWith(conflict(), drawer('42', earlier.toISOString()));
    const { id } = toast.warning.mock.calls[0][1];
    expect(id).toBeTruthy();
    toast.dismiss.mockClear();
    act(() => signIn(9, drawer('43', today.toISOString())));
    await waitFor(() => expect(toast.dismiss).toHaveBeenCalledWith(id));
  });

  it('says it in Arabic', async () => {
    await switchLanguage('ar');
    await openWith(conflict(), drawer('42', earlier.toISOString()));
    expect(toast.warning.mock.calls[0][0]).toContain(`درجك مفتوح منذ \u2068${earlierDay}`);
  });
});
