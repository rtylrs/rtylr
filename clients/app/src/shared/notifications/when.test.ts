import { describe, expect, it } from 'vitest';
import {
  fromLocalInput,
  pausePresets,
  partsIn,
  safeZone,
  shortWhen,
  snoozePresets,
  toLocalInput,
  withinWindow,
  zonedTime,
} from './when';

const presetMap = (list: { key: string; at: Date }[]) =>
  Object.fromEntries(list.map((p) => [p.key, p.at.toISOString()]));

describe('zonedTime', () => {
  it('finds the instant of a wall-clock time in a zone', () => {
    expect(zonedTime('Asia/Beirut', 2026, 12, 1, 9).toISOString()).toBe('2026-12-01T07:00:00.000Z');
    expect(zonedTime('America/New_York', 2026, 12, 1, 9).toISOString()).toBe(
      '2026-12-01T14:00:00.000Z'
    );
    // Day 32 is the 1st of the next month.
    expect(zonedTime('UTC', 2026, 12, 32, 9).toISOString()).toBe('2027-01-01T09:00:00.000Z');
  });

  it('keeps 9:00 at 9:00 across a clock change', () => {
    // New York moves to summer time on 8 March 2026.
    expect(zonedTime('America/New_York', 2026, 3, 7, 9).toISOString()).toBe(
      '2026-03-07T14:00:00.000Z'
    );
    expect(zonedTime('America/New_York', 2026, 3, 9, 9).toISOString()).toBe(
      '2026-03-09T13:00:00.000Z'
    );
  });
});

describe('snoozePresets', () => {
  it('offers an hour, later today, tomorrow 9:00 and next Monday 9:00', () => {
    // Wednesday 2 December 2026, 12:00 in Beirut.
    const now = new Date('2026-12-02T10:00:00Z');
    expect(presetMap(snoozePresets(now, 'Asia/Beirut'))).toEqual({
      hour: '2026-12-02T11:00:00.000Z',
      later: '2026-12-02T13:00:00.000Z',
      tomorrow: '2026-12-03T07:00:00.000Z',
      monday: '2026-12-07T07:00:00.000Z',
    });
  });

  it('drops later today once three hours would reach tomorrow', () => {
    // 22:30 in Beirut.
    const keys = snoozePresets(new Date('2026-12-02T20:30:00Z'), 'Asia/Beirut').map((p) => p.key);
    expect(keys).toEqual(['hour', 'tomorrow', 'monday']);
  });

  it('offers one choice on Sunday, when tomorrow is Monday', () => {
    const keys = snoozePresets(new Date('2026-12-06T10:00:00Z'), 'Asia/Beirut').map((p) => p.key);
    expect(keys).toEqual(['hour', 'later', 'tomorrow']);
  });

  it('goes to the next week on a Monday', () => {
    const monday = snoozePresets(new Date('2026-11-30T10:00:00Z'), 'Asia/Beirut').find(
      (p) => p.key === 'monday'
    );
    expect(monday?.at.toISOString()).toBe('2026-12-07T07:00:00.000Z');
  });

  it('reads the day in the reader’s zone, not the browser’s', () => {
    // 23:30 UTC on Wednesday is already Thursday 01:30 in Beirut.
    const now = new Date('2026-12-02T23:30:00Z');
    expect(presetMap(snoozePresets(now, 'Asia/Beirut')).tomorrow).toBe('2026-12-04T07:00:00.000Z');
    expect(presetMap(snoozePresets(now, 'UTC')).tomorrow).toBe('2026-12-03T09:00:00.000Z');
  });
});

describe('pausePresets', () => {
  it('pauses for 30 minutes, an hour, or until tomorrow 9:00', () => {
    expect(presetMap(pausePresets(new Date('2026-12-02T10:00:00Z'), 'Asia/Beirut'))).toEqual({
      '30m': '2026-12-02T10:30:00.000Z',
      '1h': '2026-12-02T11:00:00.000Z',
      tomorrow: '2026-12-03T07:00:00.000Z',
    });
  });
});

describe('local input', () => {
  it('round-trips a datetime-local value in the zone', () => {
    const at = fromLocalInput('2026-12-02T18:30', 'Asia/Beirut');
    expect(at?.toISOString()).toBe('2026-12-02T16:30:00.000Z');
    expect(toLocalInput(at!, 'Asia/Beirut')).toBe('2026-12-02T18:30');
    expect(fromLocalInput('not a time', 'Asia/Beirut')).toBeNull();
  });

  it('accepts only the next 30 days', () => {
    const now = new Date('2026-12-02T10:00:00Z');
    expect(withinWindow(new Date('2026-12-02T10:01:00Z'), now)).toBe(true);
    expect(withinWindow(new Date('2026-12-02T09:59:00Z'), now)).toBe(false);
    expect(withinWindow(new Date('2027-01-02T10:00:00Z'), now)).toBe(false);
    expect(withinWindow(null, now)).toBe(false);
  });
});

describe('safeZone and shortWhen', () => {
  it('falls back to a real zone for a bad one', () => {
    expect(safeZone('Asia/Beirut')).toBe('Asia/Beirut');
    expect(() => partsIn(new Date(), safeZone('Not/AZone'))).not.toThrow();
  });

  it('shows only the time today and the weekday this week', () => {
    const now = new Date('2026-12-02T10:00:00Z');
    // ICU puts a narrow no-break space before AM/PM.
    const when = (iso: string) =>
      shortWhen(new Date(iso), 'Asia/Beirut', 'en', now).replace(/\s/g, ' ');
    expect(when('2026-12-02T13:00:00Z')).toBe('3:00 PM');
    expect(when('2026-12-03T07:00:00Z')).toBe('Thu 9:00 AM');
    expect(when('2026-12-20T07:00:00Z')).toBe('Dec 20 9:00 AM');
  });
});
