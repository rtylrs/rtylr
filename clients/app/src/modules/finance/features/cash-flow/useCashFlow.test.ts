// @vitest-environment happy-dom
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { DailyCashFlow } from '@voxire/voxie/finance/statement/v1/types';
import React from 'react';

vi.mock('@voxire/api', () => ({
  unwrap: (val: unknown) => Promise.resolve(val),
  oneKitResult: (op: () => Promise<unknown>) => op(),
}));

vi.mock('../../shared/lib/clients', () => ({
  statementClient: {
    getDailyCashFlow: vi.fn(),
  },
  insightsFinancialClient: {
    getCashFlowAnalytics: vi.fn(),
  },
}));

import { useCashFlow } from './useCashFlow';
import { insightsFinancialClient, statementClient } from '../../shared/lib/clients';

const createWrapper = () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }: { children: React.ReactNode }) =>
    React.createElement(QueryClientProvider, { client }, children);
};

// The mocks follow finance.statement.v1 GetDailyCashFlow: one entry per day,
// with the amounts already in major units.
describe('useCashFlow', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  const daily = (days: DailyCashFlow[]) => ({ inflows: 0, outflows: 0, net: 0, days });

  it('requests the period and nothing else', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockResolvedValue(
      daily([{ date: '2026-01-01', inflow: 5000, outflow: 3000, net: 2000 }])
    );
    const { result } = renderHook(() => useCashFlow({ period: 'quarter' }), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    // The server derives the date range from the period itself, so sending
    // `from`/`to` was always discarded.
    expect(statementClient.getDailyCashFlow).toHaveBeenCalledWith({
      period: 'quarter',
    });
  });

  it('defaults the period to month', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockResolvedValue(daily([]));
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(statementClient.getDailyCashFlow).toHaveBeenCalledWith({ period: 'month' });
  });

  it('reads one point per day', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockResolvedValue(
      daily([
        { date: '2026-01-01', inflow: 5000, outflow: 3000, net: 2000 },
        { date: '2026-02-01', inflow: 6000, outflow: 4000, net: 2000 },
      ])
    );
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data).toHaveLength(2);
  });

  it('passes major units through without converting again', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockResolvedValue(
      daily([{ date: '2026-03-01', inflow: 8000, outflow: 5000, net: 3000 }])
    );
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data?.[0]?.month).toBe('2026-03-01');
    // 8000, not 80: the handler already applied minorToMajor. Dividing here
    // would have shown every amount at a hundredth of its value.
    expect(result.current.data?.[0]?.inflow).toBe(8000);
    expect(result.current.data?.[0]?.outflow).toBe(5000);
  });

  it('returns an empty array when there are no days', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockResolvedValue(daily([]));
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data).toEqual([]);
  });

  it('fails when the response omits the days', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockResolvedValue({});
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.error).toBeInstanceOf(TypeError);
  });

  it('reads the Insights address while the server does not know the new one', async () => {
    vi.mocked(statementClient.getDailyCashFlow).mockRejectedValue({ status: 404 });
    vi.mocked(insightsFinancialClient.getCashFlowAnalytics).mockResolvedValue({
      analytics: { trend: [{ date: '2026-03-01', inflow: 8000, outflow: 5000 }] },
    } as never);
    const { result } = renderHook(() => useCashFlow({ period: 'year' }), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(insightsFinancialClient.getCashFlowAnalytics).toHaveBeenCalledWith({ period: 'year' });
    expect(result.current.data).toEqual([{ month: '2026-03-01', inflow: 8000, outflow: 5000 }]);
  });

  it.each([403, 500])('does not ask Insights after a %s', async (status) => {
    vi.mocked(statementClient.getDailyCashFlow).mockRejectedValue({ status });
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.error).toEqual({ status });
    expect(insightsFinancialClient.getCashFlowAnalytics).not.toHaveBeenCalled();
  });

  it('starts in loading state', () => {
    vi.mocked(statementClient.getDailyCashFlow).mockReturnValue(new Promise(() => {}) as never);
    const { result } = renderHook(() => useCashFlow(), { wrapper: createWrapper() });
    expect(result.current.isLoading).toBe(true);
  });
});
