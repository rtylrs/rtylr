import type { EffectiveAccess } from '@voxire/types';
import { z } from 'zod';
import { canInsightsPermission } from '../../shared/lib/insightsPermissions';

// The definition can choose a presentation, never a URL, operation, tenant,
// permission, callback, or query result. Only trusted code binds these sources.
const registry = {
  periodFilter: { component: 'periodFilter', source: null },
  revenueComparison: { component: 'metric', source: 'revenueComparison' },
  dailyTrend: { component: 'lineChart', source: 'revenueSeries' },
  dailyRevenue: { component: 'table', source: 'revenueSeries' },
} as const;

const component = z.enum(
  Object.keys(registry) as [keyof typeof registry, ...(keyof typeof registry)[]]
);
const definition = z.strictObject({
  version: z.literal(1),
  period: z.enum(['thisMonth', 'lastMonth']),
  components: z
    .array(component)
    .min(1)
    .max(Object.keys(registry).length)
    .refine(
      (keys) => new Set(keys).size === keys.length && keys.some((key) => registry[key].source)
    ),
});

export type InsightsViewDefinition = z.infer<typeof definition>;
export type InsightsViewComponent = (typeof registry)[keyof typeof registry];
type Resolution =
  | { ok: false; reason: 'invalid' | 'forbidden' }
  | { ok: true; definition: InsightsViewDefinition; components: InsightsViewComponent[] };

/**
 * Resolve untrusted JSON again on open, refresh and access changes. Persist only
 * the definition. Each read still goes through the authorized Insights client.
 */
export function resolveInsightsView(
  raw: string,
  businessId: string,
  access: EffectiveAccess | null | undefined
): Resolution {
  if (
    !businessId ||
    !access ||
    access.businessId !== businessId ||
    !canInsightsPermission('insights:dashboard:view', access)
  ) {
    return { ok: false, reason: 'forbidden' };
  }
  if (typeof raw !== 'string' || raw.length > 4096) return { ok: false, reason: 'invalid' };
  let input: unknown;
  try {
    input = JSON.parse(raw);
  } catch {
    return { ok: false, reason: 'invalid' };
  }
  const parsed = definition.safeParse(input);
  if (!parsed.success) return { ok: false, reason: 'invalid' };
  return {
    ok: true,
    definition: parsed.data,
    components: parsed.data.components.map((key) => ({ ...registry[key] })),
  };
}
