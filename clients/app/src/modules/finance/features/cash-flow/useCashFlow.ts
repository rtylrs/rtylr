import { oneKitResult, unwrap, type ApiError } from '@voxire/api';
import { z } from 'zod';
import { useQuery } from '@tanstack/react-query';
import { insightsFinancialClient, statementClient } from '../../shared/lib/clients';
import { cashFlowDaySchema } from '../../shared/schemas/cashFlow';
import type { CashFlowPoint } from '../../shared/components/CashFlowChart';
import { unwrapList } from '../../shared/lib/unwrapList';

export interface UseCashFlowOptions {
  /**
   * Reporting granularity. The server derives the date range from the period,
   * so there is deliberately no date option here. A user-picked range needs a
   * contract change first (#910).
   */
  period?: 'month' | 'quarter' | 'year';
}

type Period = NonNullable<UseCashFlowOptions['period']>;

// TODO: remove the Insights address once every server has the Finance one. An
// older server answers 404 there, and Insights gives the same days.
async function fetchDays(period: Period) {
  try {
    const res = await unwrap(oneKitResult(() => statementClient.getDailyCashFlow({ period })));
    return unwrapList(res, 'days');
  } catch (error) {
    if ((error as Partial<ApiError>).status !== 404) throw error;
    const res = await unwrap(
      oneKitResult(() => insightsFinancialClient.getCashFlowAnalytics({ period }))
    );
    return unwrapList(res.analytics, 'trend');
  }
}

export function useCashFlow(options?: UseCashFlowOptions) {
  const period = options?.period ?? 'month';

  return useQuery({
    queryKey: ['finance', 'cash-flow', 'filter', { period }],
    queryFn: async (): Promise<CashFlowPoint[]> => {
      // One entry per day, already in major units.
      const days = z.array(cashFlowDaySchema).parse(await fetchDays(period));

      return days.map((day) => ({
        month: day.date,
        inflow: day.inflow,
        outflow: day.outflow,
      }));
    },
  });
}
