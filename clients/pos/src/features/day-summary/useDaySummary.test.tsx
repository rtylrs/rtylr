import { rememberDrawer, rememberCashAccess } from '../open-session/drawerAccess';
import { signInForClose } from '../close-session/closeTestIdentity';
import { activeCloseScope } from '../close-session/closeIdentity';
import { cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';

const { daySummaryMock, fetchSessionCashMock } = vi.hoisted(() => ({
  daySummaryMock: vi.fn(),
  fetchSessionCashMock: vi.fn(),
}));

vi.mock('../close-session/sessionCash', () => ({
  fetchSessionCash: fetchSessionCashMock,
}));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({
    daySummary: daySummaryMock,
  }),
}));

import { useDaySummary } from './useDaySummary';

describe('useDaySummary', () => {
  beforeEach(() => {
    daySummaryMock.mockReset();
    fetchSessionCashMock.mockReset();
    fetchSessionCashMock.mockRejectedValue(new TypeError('Failed to fetch'));
    signInForClose(12);
    const scope = activeCloseScope() ?? undefined;
    if (scope) {
      rememberDrawer(scope);
      rememberCashAccess(scope, 'USD');
    }
    useCashDrawerStore.setState({
      sessionId: 12, scope, cashReadable: true,
      openingFloat: 50,
      movements: [],
      opened: true,
    });
    useRegisterSessionStore.setState({
      status: 'open',
      activeSession: { id: 12, openingFloat: 50, scope },
    });
    useTillCurrencyStore.setState({ drawerCurrency: null });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it('requests today in YYYY-MM-DD when no date argument is supplied', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    vi.setSystemTime(new Date('2026-11-21T15:30:00.000Z'));

    daySummaryMock.mockResolvedValue({
      totalSales: 120,
      totalTax: 12,
      totalTips: 5,
      totalRefunds: 10,
      totalOrders: 3,
      paymentBreakdown: {},
    });

    const { result } = renderHook(() => useDaySummary());

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(daySummaryMock).toHaveBeenCalledWith({ date: '2026-11-21' });
    expect(result.current.error).toBeNull();
    expect(result.current.summary?.date).toBe('2026-11-21');
    expect(result.current.summary?.grossSales).toBe(120);
  });

  it('passes an explicit date through unchanged', async () => {
    daySummaryMock.mockResolvedValue({
      totalSales: 40,
      totalTax: 4,
      totalTips: 0,
      totalRefunds: 0,
      totalOrders: 1,
      paymentBreakdown: {},
    });

    const { result } = renderHook(() => useDaySummary('2026-11-19'));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(daySummaryMock).toHaveBeenCalledWith({ date: '2026-11-19' });
    expect(result.current.summary?.date).toBe('2026-11-19');
  });

  it('does not overstate expected cash with prior-day local drawer movements', async () => {
    useCashDrawerStore.setState({
      openingFloat: 50,
      movements: [
        { id: 'old-1', type: 'sale', amount: 15.1, at: '2026-12-03T14:55:00.000Z' },
        { id: 'today-1', type: 'sale', amount: 2.5, at: '2026-12-05T14:55:00.000Z' },
      ],
    });
    daySummaryMock.mockResolvedValue({
      totalSales: 2.5,
      totalOrders: 1,
      paymentBreakdown: { cash: 2.5 },
    });

    const { result } = renderHook(() => useDaySummary('2026-12-05'));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.summary?.openingFloat).toBe(50);
    expect(result.current.summary?.closingCash).toBe(52.5);
  });

  it('leaves an undone entry out while offline, and counts one whose undo was refused', async () => {
    const at = '2026-12-05T14:55:00.000Z';
    useCashDrawerStore.setState({
      openingFloat: 50,
      movements: [
        { id: 'undone', type: 'paid_out', amount: 20, at, undoKey: 'undo-key-gone' },
        { id: 'refused', type: 'paid_out', amount: 5, at, undoKey: 'undo-key-refused' },
      ],
    });
    useCashMovementQueueStore.setState({
      queue: [
        {
          id: 'row-1', action: 'void', status: 'failed', retries: 1, queuedAt: at,
          payload: {
            branch_id: 1, session_id: 12, employee_id: 1, amount: 5, client_entry_id: 'undo-key-refused',
            undoes: { client_entry_id: 'entry-0002' },
          },
        },
      ],
    });
    daySummaryMock.mockRejectedValue(new TypeError('Failed to fetch'));

    const { result } = renderHook(() => useDaySummary('2026-12-05'));

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.closingCash).toBe(45);
    expect(result.current.summary?.movementTotals).toEqual([
      expect.objectContaining({ kind: 'cash_out', amount: '5.000' }),
    ]);
    useCashMovementQueueStore.setState({ queue: [] });
  });

  it("shows the open session's expected cash from the server", async () => {
    fetchSessionCashMock.mockResolvedValue({
      openingFloat: 75,
      cashSales: 12,
      cashRefunds: 2,
      drops: 0,
      paidIns: 0,
      paidOuts: 0,
      expectedCash: 85,
    });
    daySummaryMock.mockResolvedValue({
      totalSales: 40,
      totalOrders: 3,
      paymentBreakdown: { cash: 30 },
    });

    const { result } = renderHook(() => useDaySummary('2026-12-05'));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.summary?.closingCash).toBe(85);
    expect(result.current.summary?.expectedCashSource).toBe('server');
    expect(result.current.summary?.cashSalesAllRegisters).toBe(30);
  });

  it('does not fall back to local amounts after a refusal', async () => {
    useTillCurrencyStore.setState({ base: { code: 'KWD', minorUnits: 3 } });
    fetchSessionCashMock.mockRejectedValue(Object.assign(new Error('Forbidden'), { statusCode: 403 }));
    daySummaryMock.mockResolvedValue({ totalSales: 25, totalOrders: 1 });
    const { result } = renderHook(() => useDaySummary());
    await waitFor(() => expect(result.current.summary?.grossSales).toBe(25));
    expect(result.current.summary?.currency).toBe('KWD');
    expect(result.current.summary?.openingFloat).toBeUndefined();
    expect(result.current.summary?.closingCash).toBeUndefined();
    expect(result.current.summary?.cashDrops).toBeUndefined();
  });

  it('does not reuse a local float from another drawer while offline', async () => {
    useCashDrawerStore.setState({ sessionId: 13 });
    daySummaryMock.mockResolvedValue({ totalSales: 25, totalOrders: 1 });
    const { result } = renderHook(() => useDaySummary());
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.closingCash).toBeUndefined();
  });

  it('preserves a real zero float offline', async () => {
    useCashDrawerStore.setState({ openingFloat: 0 });
    daySummaryMock.mockResolvedValue({ totalSales: 25, totalOrders: 1 });
    const { result } = renderHook(() => useDaySummary());
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.closingCash).toBe(0);
  });

  it("keeps showing the drawer's currency once its session can no longer be read", async () => {
    // Close Session read the lira session's cash before closing it; now the
    // session is closed and the read fails.
    const scope = activeCloseScope();
    if (scope) rememberCashAccess(scope, 'LBP');
    useTillCurrencyStore.setState({ drawerCurrency: 'LBP' });
    daySummaryMock.mockResolvedValue({ totalSales: 0, totalOrders: 0, paymentBreakdown: {} });

    const { result } = renderHook(() => useDaySummary());

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.currency).toBe('LBP');
  });

  it("keeps the drawer's currency in the offline summary too", async () => {
    const scope = activeCloseScope();
    if (scope) rememberCashAccess(scope, 'KWD');
    useTillCurrencyStore.setState({ drawerCurrency: 'KWD' });
    daySummaryMock.mockRejectedValue(new TypeError('Failed to fetch'));

    const { result } = renderHook(() => useDaySummary());

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.currency).toBe('KWD');
  });
});
