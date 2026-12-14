import React from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import CloseSessionScreen from './index';

const closeSession = vi.hoisted(() => vi.fn());
const closeDrawer = vi.hoisted(() => vi.fn());
const enqueue = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), warning: vi.fn() }));

vi.mock('@voxire/api', () => ({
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
vi.mock('./sessionCash', () => ({ fetchSessionCash }));

vi.mock('./closeSessionWorkflow', async () => {
  const actual = await vi.importActual<typeof import('./closeSessionWorkflow')>(
    './closeSessionWorkflow'
  );
  return {
    ...actual,
    closeSessionWithFallback: vi.fn(
      async ({
        closeSession: doClose,
        payload,
      }: {
        closeSession: (p: unknown) => Promise<void>;
        payload: unknown;
      }) => {
        await doClose(payload);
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
      openingFloat: 100,
      cashSales: 20,
      cashRefunds: 2.5,
      drops: 0,
      paidIns: 0,
      paidOuts: 0,
      expectedCash: 117.5,
      otherCurrencies: [],
    });
    render(<CloseSessionScreen />);

    expect(await screen.findByText('Cash sales, this register')).toBeTruthy();
    expect(screen.getByText('Expected cash in drawer').nextElementSibling?.textContent).toContain('117.50');
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '120' } });
    expect(screen.getByText(/Variance:/).textContent).toContain('2.50');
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

  it("labels the device's own figure when the server cannot be reached", async () => {
    fetchSessionCash.mockRejectedValue(new Error('offline'));
    render(<CloseSessionScreen />);

    const label = await screen.findByText('Expected cash in drawer (this device, offline)');
    expect(label.nextElementSibling?.textContent).toContain('100.00');
    expect(screen.queryByText('Cash sales, this register')).toBeNull();
  });
});
