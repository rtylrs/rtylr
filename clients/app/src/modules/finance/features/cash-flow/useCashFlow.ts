import { oneKitResult, unwrap } from '@voxire/api';
import { z } from 'zod';
import { useQuery } from '@tanstack/react-query';
import { statementClient } from '../../shared/lib/clients';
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

export function useCashFlow(options?: UseCashFlowOptions) {
  const period = options?.period ?? 'month';

  return useQuery({
    queryKey: ['finance', 'cash-flow', 'filter', { period }],
    queryFn: async (): Promise<CashFlowPoint[]> => {
      const res = await unwrap(oneKitResult(() => statementClient.getDailyCashFlow({ period })));

      // One entry per day, already in major units.
      const days = z.array(cashFlowDaySchema).parse(unwrapList(res, 'days'));

      return days.map((day) => ({
        month: day.date,
        inflow: day.inflow,
        outflow: day.outflow,
      }));
    },
  });
}
