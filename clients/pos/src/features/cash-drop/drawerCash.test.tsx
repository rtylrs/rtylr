import React from 'react';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const server = vi.hoisted(() => ({ listSessions: vi.fn(), getSessionCash: vi.fn() }));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'SessionServiceClient' ? server : new Proxy({}, { get: () => async () => ({}) }),
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({ loading: false, failed: false }),
}));
vi.mock('../register/useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => ({ enabled: undefined, loading: false }),
}));

import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { switchLanguage } from '../../test/i18n';
import RegisterScreen from '../register/index';
import CashDropScreen from './index';
import { openTradeDrawer, resetTradeDrawer } from './tradeFixture';

const failure = (statusCode: number) => Object.assign(new Error('failed'), { statusCode });
const slow = { timeout: 3000 };

describe.each([
  ['Register', RegisterScreen],
  ['Cash Drop', CashDropScreen],
])('the cash %s says is in the drawer', (_name, Screen) => {
  beforeEach(() => {
    resetTradeDrawer();
    openTradeDrawer();
    // This browser saw a 50.00 float and two sales of 2.50, not the two split orders worth 6.00.
    useCashDrawerStore.setState({
      openingFloat: 50,
      cashReadable: true,
      movements: ['1', '2'].map((id) => ({
        id, type: 'sale' as const, amount: 2.5, reason: id, at: '2026-12-29T08:00:00.000Z',
      })),
    });
    useTillCurrencyStore.setState({
      base: { code: 'USD', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
    server.listSessions.mockReset().mockResolvedValue({
      sessions: [{ id: '10', status: 'open', staffId: '1', locationId: '1' }],
    });
    server.getSessionCash.mockReset().mockResolvedValue({
      cash: { currency: 'USD', openingFloat: 50, cashSales: 11, expectedCash: 61 },
    });
  });

  afterEach(async () => {
    vi.useRealTimers();
    cleanup();
    useOfflineQueueStore.setState({ queue: [] });
    resetTradeDrawer();
    await switchLanguage('en');
  });

  it("is the server's figure", async () => {
    render(<Screen />);

    expect(await screen.findByText('$61.00')).toBeTruthy();
    expect(screen.queryByText('$55.00')).toBeNull();
    expect(screen.queryByText(/this device/i)).toBeNull();
  });

  it.each([
    ['the connection is lost', new TypeError('Failed to fetch')],
    ['the server fails', failure(503)],
  ])("is this device's own count, and says so, when %s", async (_when, error) => {
    server.getSessionCash.mockRejectedValue(error);
    render(<Screen />);

    expect(await screen.findByText('$55.00')).toBeTruthy();
    expect(screen.getByText('Expected cash, this device only')).toBeTruthy();
    expect(screen.getByText(/counts only what was recorded on this device/)).toBeTruthy();
  });

  it('is hidden from someone the server refuses', async () => {
    server.getSessionCash.mockRejectedValue(failure(403));
    render(<Screen />);

    await waitFor(() => expect(useCashDrawerStore.getState().cashReadable).toBe(false));
    expect(screen.queryByText('$55.00')).toBeNull();
    expect(screen.queryByText(/expected cash/i)).toBeNull();
  });

  it('stays hidden when the server fails for someone who was refused before', async () => {
    useCashDrawerStore.setState({ cashReadable: false });
    server.getSessionCash.mockRejectedValue(failure(503));
    render(<Screen />);

    await waitFor(() => expect(server.getSessionCash).toHaveBeenCalled());
    await act(async () => undefined);
    expect(screen.queryByText(/expected cash/i)).toBeNull();
    expect(useCashDrawerStore.getState().cashReadable).toBe(false);
  });

  it('is read again after money moves and when the connection returns', async () => {
    render(<Screen />);
    await screen.findByText('$61.00');

    server.getSessionCash.mockResolvedValue({ cash: { currency: 'USD', openingFloat: 50, expectedCash: 41 } });
    act(() => useCashDrawerStore.getState().cashDrop(20));
    expect(await screen.findByText('$41.00', undefined, slow)).toBeTruthy();

    server.getSessionCash.mockRejectedValue(new TypeError('Failed to fetch'));
    act(() => { window.dispatchEvent(new Event('offline')); });
    expect(await screen.findByText('Expected cash, this device only', undefined, slow)).toBeTruthy();

    server.getSessionCash.mockResolvedValue({ cash: { currency: 'USD', openingFloat: 50, expectedCash: 42 } });
    act(() => { window.dispatchEvent(new Event('online')); });
    expect(await screen.findByText('$42.00', undefined, slow)).toBeTruthy();
    expect(screen.queryByText('Expected cash, this device only')).toBeNull();
  });

  // A sale whose answer was lost may be in the server's figure already.
  it.each([
    ['an entry that was never sent', () => useCashMovementQueueStore.setState({
      queue: [{
        id: 'q1', action: 'drop', status: 'pending', businessId: '101', retries: 0, queuedAt: '2026-12-29T08:00:00.000Z',
        payload: { session_id: 10, branch_id: 1, terminal_id: 2, employee_id: 3, amount: 20 },
      }],
    })],
    ['a sale whose answer was lost', () => {
      const store = useOfflineQueueStore.getState();
      const sale = store.enqueue({ sessionId: '10', locationId: '1' } as Parameters<typeof store.enqueue>[0], {
        businessId: '101', sessionId: 10, locationId: 1,
      });
      store.markFailed(sale.id, 'Failed to fetch', true);
    }],
  ])('says that it may lack %s', async (_what, queue) => {
    queue();
    render(<Screen />);

    await screen.findByText('$61.00');
    const note = screen.getByText(/still waiting on this device/).textContent;
    expect(note).toBe('Sales and entries still waiting on this device may be missing from this figure.');
  });

  it("is this device's own count once the server takes longer than 10 seconds", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    server.getSessionCash.mockReturnValue(new Promise(() => undefined));
    render(<Screen />);

    await act(() => vi.advanceTimersByTimeAsync(9_000));
    expect(screen.getAllByLabelText("Reading the drawer's cash")).toHaveLength(2);
    expect(screen.queryByText('$55.00')).toBeNull();

    await act(() => vi.advanceTimersByTimeAsync(2_000));
    expect(screen.getByText('$55.00')).toBeTruthy();
    expect(screen.getByText('Expected cash, this device only')).toBeTruthy();
  });

  it('never shows the figure of the drawer before, when its answer comes late', async () => {
    let answer: (value: unknown) => void = () => undefined;
    server.getSessionCash.mockReturnValueOnce(new Promise((resolve) => { answer = resolve; }));
    render(<Screen />);
    await waitFor(() => expect(server.getSessionCash).toHaveBeenCalledOnce());

    server.listSessions.mockResolvedValue({ sessions: [{ id: '11', status: 'open', staffId: '1', locationId: '1' }] });
    server.getSessionCash.mockResolvedValue({ cash: { currency: 'USD', openingFloat: 20, expectedCash: 20 } });
    act(() => { openTradeDrawer(11); });
    await act(async () => answer({ cash: { currency: 'USD', openingFloat: 50, expectedCash: 61 } }));

    expect(await screen.findAllByText('$20.00', undefined, slow)).toHaveLength(2);
    expect(screen.queryByText('$61.00')).toBeNull();
  });

  it('is read again after a cash refund of a split order, and takes it off the own count', async () => {
    render(<Screen />);
    await screen.findByText('$61.00');

    server.getSessionCash.mockResolvedValue({ cash: { currency: 'USD', openingFloat: 50, expectedCash: 63 } });
    act(() => useCashDrawerStore.getState().recordSplitCash(6, '700'));
    act(() => useCashDrawerStore.getState().recordCashRefund(4, '700'));
    expect(await screen.findByText('$63.00', undefined, slow)).toBeTruthy();

    server.getSessionCash.mockRejectedValue(new TypeError('Failed to fetch'));
    act(() => { window.dispatchEvent(new Event('offline')); });
    // 50.00, two sales of 2.50, 6.00 in cash of the split order, less 4.00.
    expect(await screen.findByText('$57.00', undefined, slow)).toBeTruthy();
  });

  it('is in lira when the drawer is', async () => {
    useCashDrawerStore.setState({ movements: [] });
    useTillCurrencyStore.setState({ drawerCurrency: 'LBP' });
    server.getSessionCash.mockResolvedValue({
      cash: { currency: 'LBP', openingFloat: 4_475_000, expectedCash: 5_459_500 },
    });
    render(<Screen />);

    expect((await screen.findByText(/5,459,500/)).textContent).toMatch(/LBP/);
    expect(screen.getByText(/4,475,000/).textContent).toMatch(/LBP/);
    expect(screen.queryByText(/\$/)).toBeNull();
  });

  it('has its label in Arabic', async () => {
    await switchLanguage('ar');
    server.getSessionCash.mockRejectedValue(new TypeError('Failed to fetch'));
    render(<Screen />);

    expect(await screen.findByText('النقد المتوقع، على هذا الجهاز فقط')).toBeTruthy();
  });
});
