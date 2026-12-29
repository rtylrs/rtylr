import React from 'react';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import CloseSessionScreen from './index';

const closeSession = vi.hoisted(() => vi.fn());
const closeDrawer = vi.hoisted(() => vi.fn());
const enqueue = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ closeSession }),
}));

vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('../day-summary/useDaySummary', () => ({
  useDaySummary: () => ({ summary: null }),
}));

vi.mock('../../shared/stores/cashDrawerStore', () => ({
  useCashDrawerStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      movements: [],
      openingFloat: 100,
      expectedCash: () => 100,
      closeDrawer,
    }),
}));

vi.mock('../../shared/stores/sessionCloseQueueStore', () => ({
  useSessionCloseQueueStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ enqueue }),
}));

const fetchSessionCash = vi.hoisted(() => vi.fn());
vi.mock('./sessionCount', () => ({
  readSessionCount: async () => {
    const cash = await fetchSessionCash();
    return cash ? { kind: 'cash', cash } : { kind: 'blocked', reason: 'denied' };
  },
}));

vi.mock('./closeSessionWorkflow', async () => {
  const actual = await vi.importActual<typeof import('./closeSessionWorkflow')>(
    './closeSessionWorkflow'
  );
  return {
    ...actual,
    closeSessionWithFallback: vi.fn(
      async ({ payload }: { payload: unknown }) => {
        await closeSession(payload);
        return { status: 'online' as const };
      }
    ),
    resolveOpenSessionId: vi.fn(async () => 5),
  };
});


// The drawer on this device holds 100 (the mocked local figure). The server
// counts this session at 117.50, and that is the figure Close Session must
// show and measure the count against, the same one Day Summary shows.
describe('CloseSessionScreen expected cash', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("shows the session's expected cash from the server", async () => {
    fetchSessionCash.mockResolvedValue({
      currency: 'USD',
      openingFloat: 100,
      cashSales: 20,
      cashRefunds: 2.5,
      drops: 0,
      paidIns: 0,
      paidOuts: 0,
      expectedCash: 117.5,
      movementTotals: [
        { currency: 'KWD', kind: 'expense', paymentMethod: 'cash', amount: '1.235' },
        { currency: 'USD', kind: 'customer_payment', paymentMethod: 'card', amount: '12.500' },
      ],
      otherCurrencies: [],
    });
    render(<CloseSessionScreen />);

    expect(await screen.findByText('Cash sales, this register')).toBeTruthy();
    expect(screen.getByText('KWD 1.235')).toBeTruthy();
    expect(screen.getByText('Customer payment · Card')).toBeTruthy();
    expect(screen.getByText('Expected cash in drawer').nextElementSibling?.textContent).toContain('117.50');
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '120' } });
    expect(screen.getByText(/Variance:/).textContent).toContain('2.50');
  });

  it('says when the drawer was opened on an earlier day, and nothing on the same day', async () => {
    fetchSessionCash.mockResolvedValue(null);
    const opened = (openedAt: string) =>
      useRegisterSessionStore.setState({ activeSession: { id: 5, openingFloat: 50, openedAt } });
    opened(new Date().toISOString());
    render(<CloseSessionScreen />);
    expect(screen.queryByText(/This is your own drawer, open since/)).toBeNull();

    act(() => opened('2026-12-11T12:09:05Z'));
    expect(screen.getByText(/This is your own drawer, open since .*2026/)).toBeTruthy();
    act(() => useRegisterSessionStore.setState({ activeSession: null }));
  });

  it('shows what the drawer should hold in every other currency', async () => {
    fetchSessionCash.mockResolvedValue({
      currency: 'USD',
      openingFloat: 100,
      cashSales: 0,
      cashRefunds: 0,
      drops: 0,
      paidIns: 0,
      paidOuts: 0,
      expectedCash: 100,
      otherCurrencies: [{ currency: 'LBP', cashIn: 500000, cashOut: 100000, expectedCash: 400000 }],
    });
    render(<CloseSessionScreen />);

    const label = await screen.findByText('Expected in LBP');
    expect(label.nextElementSibling?.textContent).toMatch(/LBP\s?400,000/);
  });

  it('shows a lira session in lira, never with a dollar sign', async () => {
    fetchSessionCash.mockResolvedValue({
      currency: 'LBP',
      openingFloat: 895000,
      cashSales: 0,
      cashRefunds: 0,
      drops: 0,
      paidIns: 0,
      paidOuts: 0,
      expectedCash: 895000,
      otherCurrencies: [],
    });
    render(<CloseSessionScreen />);

    const label = await screen.findByText('Expected cash in drawer');
    expect(label.nextElementSibling?.textContent).toMatch(/LBP\s?895,000/);
    expect(label.nextElementSibling?.textContent).not.toContain('$');
    expect(screen.getByText(/Variance:/).textContent).not.toContain('$');
  });

  it('counts each currency and sends only the ones counted', async () => {
    fetchSessionCash.mockResolvedValue({
      currency: 'USD',
      openingFloat: 80,
      cashSales: 0,
      cashRefunds: 0,
      drops: 0,
      paidIns: 0,
      paidOuts: 0,
      expectedCash: 80,
      otherCurrencies: [
        { currency: 'LBP', cashIn: 895000, cashOut: 0, expectedCash: 895000 },
        { currency: 'KWD', cashIn: 3.075, cashOut: 0, expectedCash: 3.075 },
        { currency: 'EUR', cashIn: 10, cashOut: 0, expectedCash: 10 },
      ],
    });
    render(<CloseSessionScreen />);

    fireEvent.change(await screen.findByLabelText('Counted in LBP'), { target: { value: '890000' } });
    fireEvent.change(screen.getByLabelText('Counted in KWD'), { target: { value: '3.075' } });
    expect(screen.getByText(/Variance in LBP/).textContent).toMatch(/-LBP\s?5,000|LBP\s?-5,000/);
    expect(screen.getByText(/Variance in KWD/).textContent).toMatch(/KWD\s?0\.000/);
    expect(screen.queryByText(/Variance in EUR/)).toBeNull();

    // The own-currency count is the first field; the others follow it.
    fireEvent.change(screen.getAllByRole('spinbutton')[0], { target: { value: '79.5' } });
    fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));

    await vi.waitFor(() => expect(closeSession).toHaveBeenCalled());
    // The fallback is mocked to hand the payload straight through; the
    // request it becomes is pinned in closeSessionWorkflow.test.ts.
    expect(closeSession.mock.calls[0][0]).toMatchObject({
      closingFloat: 79.5,
      counts: [
        { currency: 'LBP', counted: 890000 },
        { currency: 'KWD', counted: 3.075 },
      ],
    });
  });

  it('revalidates cash access on focus while keeping the typed count', async () => {
    fetchSessionCash.mockResolvedValue({ currency: 'USD', cashSales: 0, cashRefunds: 0, expectedCash: 117, otherCurrencies: [] });
    render(<CloseSessionScreen />);
    await screen.findByText('Expected cash in drawer');
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '111' } });
    fetchSessionCash.mockResolvedValue(null);
    await act(async () => { window.dispatchEvent(new Event('focus')); });
    expect(screen.queryByText(/Variance:/)).toBeNull();
    expect(screen.getByDisplayValue('111')).toBeTruthy();
  });

  it('hides both the zero confirmation and variance on denied recheck', async () => {
    fetchSessionCash.mockResolvedValue({ currency: 'USD', cashSales: 0, cashRefunds: 0, expectedCash: 117, otherCurrencies: [] });
    render(<CloseSessionScreen />);
    await screen.findByText('Expected cash in drawer');
    fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));
    const confirm = await screen.findByRole('button', { name: 'Close anyway' });
    fetchSessionCash.mockResolvedValue(null);
    fireEvent.click(confirm);
    await screen.findByRole('alert');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByText(/Variance:/)).toBeNull();
    expect(screen.queryByText(/Expected cash in drawer/)).toBeNull();
    expect(closeSession).not.toHaveBeenCalled();
  });

  it('retains the typed count across a denied recheck without submitting', async () => {
    fetchSessionCash.mockResolvedValue({ currency: 'USD', cashSales: 0, cashRefunds: 0, expectedCash: 117, otherCurrencies: [] });
    render(<CloseSessionScreen />);
    await screen.findByText('Expected cash in drawer');
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '110' } });
    fetchSessionCash.mockResolvedValue(null);
    fireEvent.click(screen.getByRole('button', { name: 'Close Session' }));
    await screen.findByRole('alert');
    expect(screen.getByDisplayValue('110')).toBeTruthy();
    expect(screen.queryByText(/Variance:/)).toBeNull();
    expect(closeSession).not.toHaveBeenCalled();
  });
});
