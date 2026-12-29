import { describe, expect, it } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { resolveInsightsView, type InsightsViewDefinition } from './viewSchema';

const pilot: InsightsViewDefinition = {
  version: 1,
  period: 'thisMonth',
  components: ['periodFilter', 'revenueComparison', 'dailyTrend', 'dailyRevenue'],
};
const saved = JSON.stringify(pilot);
const viewer = createEffectiveAccess('insights', { permissions: ['insights:dashboard:view'] });

describe('Insights view definitions', () => {
  it('resolves ordered components to fixed read sources without embedding data', () => {
    expect(resolveInsightsView(saved, '1', viewer)).toEqual({
      ok: true,
      definition: pilot,
      components: [
        { component: 'periodFilter', source: null },
        { component: 'metric', source: 'revenueComparison' },
        { component: 'lineChart', source: 'revenueSeries' },
        { component: 'table', source: 'revenueSeries' },
      ],
    });
  });

  it('requires current business access every time a saved definition is resolved', () => {
    expect(resolveInsightsView(saved, '1', viewer).ok).toBe(true);
    for (const access of [
      null,
      undefined,
      createEffectiveAccess('insights'),
      createEffectiveAccess('insights', { isOwner: true, appIds: [] }),
      createEffectiveAccess('insights', { isAdmin: true, appIds: [] }),
      createEffectiveAccess('insights', {
        permissions: ['insights:dashboard:view'],
        licensed: false,
      }),
      createEffectiveAccess('insights', {
        permissions: ['insights:dashboard:view'],
        hasAccess: false,
      }),
      createEffectiveAccess('insights', { permissions: ['insights:reports:export'] }),
      { ...viewer, businessId: '2' },
    ]) {
      expect(resolveInsightsView(saved, '1', access)).toEqual({ ok: false, reason: 'forbidden' });
    }
  });

  it.each([
    { version: 2 },
    { businessId: '2' },
    { permission: 'insights:dashboard:view' },
    { endpoint: '/finance' },
    { source: 'orders' },
    { onClick: 'alert(1)' },
    { results: [123] },
    { period: 'javascript:void(0)' },
    { components: [] },
    { components: ['periodFilter'] },
    { components: ['dailyTrend', 'dailyTrend'] },
    { components: ['dailyTrend', 'script'] },
    { components: ['constructor'] },
    { components: ['__proto__'] },
    { components: [{ component: 'metric', source: 'orders' }] },
  ])('rejects unsupported input %j', (patch) => {
    expect(resolveInsightsView(JSON.stringify({ ...pilot, ...patch }), '1', viewer)).toEqual({
      ok: false,
      reason: 'invalid',
    });
  });

  it('rejects malformed, oversized and prototype-bearing JSON', () => {
    for (const raw of [
      '{',
      'null',
      ' '.repeat(4096) + saved,
      `{"__proto__":{},${saved.slice(1)}`,
    ]) {
      expect(resolveInsightsView(raw, '1', viewer)).toEqual({ ok: false, reason: 'invalid' });
    }
  });
});
