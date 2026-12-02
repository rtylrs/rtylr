import { describe, expect, it } from 'vitest';
import {
  computeNavOrderCounts,
  describeNavCount,
  formatNavCount,
  hasNavCount,
} from './navOrderCounts';

describe('computeNavOrderCounts', () => {
  it('counts pending orders as new and everything up to ready as live', () => {
    const counts = computeNavOrderCounts({ pending: 2, confirmed: 1, preparing: 1, ready: 1 });

    expect(counts.orders).toEqual({ newCount: 2, liveCount: 5 });
  });

  it('counts unstarted kitchen tickets as new and the whole kitchen line as live', () => {
    const counts = computeNavOrderCounts({ pending: 4, confirmed: 1, preparing: 2, ready: 3 });

    // Pending orders are not on the KDS until someone accepts them.
    expect(counts.kds).toEqual({ newCount: 1, liveCount: 6 });
  });

  it('treats missing or nonsense totals as zero', () => {
    const counts = computeNavOrderCounts({
      pending: Number.NaN,
      confirmed: -3,
      preparing: 0,
      ready: 2,
    });

    expect(counts.orders).toEqual({ newCount: 0, liveCount: 2 });
    expect(counts.kds).toEqual({ newCount: 0, liveCount: 2 });
  });
});

describe('nav count display', () => {
  it('caps the shown number at 99+', () => {
    expect(formatNavCount(99)).toBe('99');
    expect(formatNavCount(100)).toBe('99+');
  });

  it('builds the accessible name from the capped counts', () => {
    expect(describeNavCount('Orders', { newCount: 2, liveCount: 5 })).toBe('Orders, 2 new, 5 live');
    expect(describeNavCount('KDS', { newCount: 0, liveCount: 140 })).toBe('KDS, 0 new, 99+ live');
  });

  it('has nothing to show when both counts are zero', () => {
    expect(hasNavCount({ newCount: 0, liveCount: 0 })).toBe(false);
    expect(hasNavCount(undefined)).toBe(false);
    expect(hasNavCount({ newCount: 0, liveCount: 1 })).toBe(true);
  });
});
