import { z } from 'zod';

/** A day of finance.statement.v1 GetDailyCashFlow, in major units. */
export const cashFlowDaySchema = z.object({
  date: z.string().default(''),
  inflow: z.number().default(0),
  outflow: z.number().default(0),
  net: z.number().default(0),
});

// Chart-facing point shape (major units, used by CashFlowChart).
export const cashFlowPointSchema = z.object({
  month: z.string().default(''),
  inflow: z.number().default(0),
  outflow: z.number().default(0),
});
