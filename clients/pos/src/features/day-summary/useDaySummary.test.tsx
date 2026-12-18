import { renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';

const { daySummaryMock, fetchSessionCashMock } = vi.hoisted(() => ({
  daySummaryMock: vi.fn(),
  fetchSessionCashMock: vi.fn(),
}));

vi.mock('../close-session/sessionCash', () => ({
  fetchSessionCash: fetchSessionCashMock,
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    daySummary: daySummaryMock,
  }),
}));

import { useDaySummary } from './useDaySummary';

describe('useDaySummary', () => {
  beforeEach(() => {
    daySummaryMock.mockReset();
    fetchSessionCashMock.mockReset();
    fetchSessionCashMock.mockRejectedValue(new Error('offline'));
    useCashDrawerStore.setState({
      sessionId: null,
      openingFloat: 50,
      movements: [],
      opened: true,
    });
    useRegisterSessionStore.setState({
      status: 'open',
      activeSession: null,
    });
    useTillCurrencyStore.setState({ drawerCurrency: null });
  });

  afterEach(() => {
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

  it('falls back to active server session opening float when local drawer float is zero', async () => {
    useCashDrawerStore.setState({ openingFloat: 0, movements: [] });
    useRegisterSessionStore.setState({
      status: 'open',
      activeSession: { id: 12, openingFloat: 75, openedAt: '2026-12-05T08:00:00Z' },
    });
    daySummaryMock.mockResolvedValue({
      totalSales: 10,
      totalOrders: 1,
      paymentBreakdown: { cash: 10 },
    });

    const { result } = renderHook(() => useDaySummary('2026-12-05'));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.summary?.openingFloat).toBe(75);
    // Offline: the float only. The day's 10 of cash sales were business-wide
    // and are not this drawer's.
    expect(result.current.summary?.closingCash).toBe(75);
    expect(result.current.summary?.expectedCashSource).toBe('device');
  });

  it("keeps showing the drawer's currency once its session can no longer be read", async () => {
    // Close Session read the lira session's cash before closing it; now the
    // session is closed and the read fails.
    useTillCurrencyStore.setState({ drawerCurrency: 'LBP' });
    daySummaryMock.mockResolvedValue({ totalSales: 0, totalOrders: 0, paymentBreakdown: {} });

    const { result } = renderHook(() => useDaySummary());

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.currency).toBe('LBP');
  });

  it("keeps the drawer's currency in the offline summary too", async () => {
    useTillCurrencyStore.setState({ drawerCurrency: 'KWD' });
    daySummaryMock.mockRejectedValue(new Error('offline'));

    const { result } = renderHook(() => useDaySummary());

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.summary?.currency).toBe('KWD');
  });
});
