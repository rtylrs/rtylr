import { describe, expect, it } from 'vitest';
import { historyRange, presetRangeInTimeZone, todayInTimeZone } from './registerDateRange';

describe('registerDateRange', () => {
  it('includes only the selected business day across a daylight saving change', () => {
    expect(historyRange('2026-03-08', '2026-03-08', 'America/New_York')).toEqual({
      from: '2026-03-08T05:00:00.000Z',
      to: '2026-03-09T04:00:00.000Z',
    });
  });
  it('resolves today in the business reporting time zone across midnight and month boundaries', () => {
    // 2026-11-30 22:30:00 UTC is 2026-12-01 00:30:00 in Asia/Beirut (UTC+2)
    // and 2026-11-30 17:30:00 in America/New_York (UTC-5).
    const instant = new Date('2026-11-30T22:30:00Z');

    expect(todayInTimeZone('Asia/Beirut', instant)).toBe('2026-12-01');
    expect(todayInTimeZone('America/New_York', instant)).toBe('2026-11-30');
    expect(todayInTimeZone('UTC', instant)).toBe('2026-11-30');
  });

  it('computes presets in the business time zone without shifting across month boundaries', () => {
    const instant = new Date('2026-11-30T22:30:00Z');

    expect(presetRangeInTimeZone('month', 'Asia/Beirut', instant)).toEqual({
      from: '2026-12-01',
      to: '2026-12-01',
    });
    expect(presetRangeInTimeZone('7d', 'Asia/Beirut', instant)).toEqual({
      from: '2026-11-25',
      to: '2026-12-01',
    });
    expect(presetRangeInTimeZone('30d', 'Asia/Beirut', instant)).toEqual({
      from: '2026-11-02',
      to: '2026-12-01',
    });

    // Same instant in New York is still November 30.
    expect(presetRangeInTimeZone('month', 'America/New_York', instant)).toEqual({
      from: '2026-11-01',
      to: '2026-11-30',
    });
  });
});
