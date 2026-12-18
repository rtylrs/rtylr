import { describe, it, expect } from 'vitest';

import {
  formatEffortMinutes,
  parseEffortInput,
  EFFORT_PRESETS,
  MAX_EFFORT_MINUTES,
  WORKDAY_MINUTES,
} from './effortPresets';

describe('formatEffortMinutes', () => {
  it('returns "-" for undefined', () => {
    expect(formatEffortMinutes(undefined)).toBe('-');
  });

  it('returns "-" for 0', () => {
    expect(formatEffortMinutes(0)).toBe('-');
  });

  it('returns "-" for negative values', () => {
    expect(formatEffortMinutes(-10)).toBe('-');
  });

  it('formats minutes under 60 as "Xm"', () => {
    expect(formatEffortMinutes(15)).toBe('15m');
    expect(formatEffortMinutes(45)).toBe('45m');
    expect(formatEffortMinutes(59)).toBe('59m');
  });

  it('formats exactly 60 minutes as "1h"', () => {
    expect(formatEffortMinutes(60)).toBe('1h');
  });

  it('formats whole-hour values without decimal', () => {
    expect(formatEffortMinutes(120)).toBe('2h');
    expect(formatEffortMinutes(240)).toBe('4h');
  });

  it('formats fractional hours with one decimal', () => {
    expect(formatEffortMinutes(90)).toBe('1.5h');
    expect(formatEffortMinutes(150)).toBe('2.5h');
  });

  it('formats whole and half working days as days', () => {
    expect(formatEffortMinutes(480)).toBe('1d');
    expect(formatEffortMinutes(720)).toBe('1.5d');
    expect(formatEffortMinutes(960)).toBe('2d');
  });

  it('keeps hours for values over a day that are not a half-day multiple', () => {
    expect(formatEffortMinutes(540)).toBe('9h');
  });
});

describe('EFFORT_PRESETS', () => {
  it('contains the expected values in order, ending at one working day', () => {
    expect([...EFFORT_PRESETS]).toEqual([15, 30, 60, 120, 240, WORKDAY_MINUTES]);
  });
});

describe('parseEffortInput', () => {
  it.each([
    ['90m', 90],
    ['3h', 180],
    ['1.5h', 90],
    ['1,5h', 90],
    ['1d', 480],
    ['1.5d', 720],
    ['2D', 960],
    ['1h 30m', 90],
    ['1h30m', 90],
    ['  45M  ', 45],
  ])('parses %j as %i minutes', (input, minutes) => {
    expect(parseEffortInput(input)).toBe(minutes);
  });

  it.each(['', '   ', 'abc', '0', '0h', '-2h', '3x', 'h'])('rejects %j', (input) => {
    expect(parseEffortInput(input)).toBeNull();
  });

  it('rejects more than the maximum effort', () => {
    expect(parseEffortInput(`${MAX_EFFORT_MINUTES + 1}m`)).toBeNull();
    expect(parseEffortInput('20d')).toBe(MAX_EFFORT_MINUTES);
  });
});
