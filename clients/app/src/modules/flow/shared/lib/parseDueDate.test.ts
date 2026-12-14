import { describe, expect, it } from 'vitest';
import { parseDueDateInput } from './parseDueDate';

// Pinned to a local mid-December afternoon: late enough in the year that a
// day/month typed without a year can fall either side of today, which is where
// the roll-forward rule and a naive "this year" reading disagree.
const today = new Date(2026, 11, 14, 15, 30);
const parse = (raw: string, locale?: string): string | null =>
  parseDueDateInput(raw, today, locale, { today: "aujourd'hui", tomorrow: 'demain' });

describe('parseDueDateInput (T-348)', () => {
  it.each([
    ['2026-12-20', '2026-12-20'],
    ['2027-1-5', '2027-01-05'],
    ['20/12', '2026-12-20'],
    ['20/12/2027', '2027-12-20'],
    ['20.12.27', '2027-12-20'],
    ['20-12', '2026-12-20'],
    ['20 Dec', '2026-12-20'],
    ['Dec 20', '2026-12-20'],
    ['20 december 2027', '2027-12-20'],
    ['dec 20, 2027', '2027-12-20'],
    ['  TODAY ', '2026-12-14'],
    ['tomorrow', '2026-12-15'],
    ['demain', '2026-12-15'],
    ['+3', '2026-12-17'],
    ['+3d', '2026-12-17'],
    ['+ 2w', '2026-12-28'],
    ['+20d', '2027-01-03'],
  ])('reads %j as %s', (raw, expected) => {
    expect(parse(raw)).toBe(expected);
  });

  it('rolls a yearless date that has passed into next year, but keeps today', () => {
    expect(parse('10/12')).toBe('2027-12-10');
    expect(parse('5 Jan')).toBe('2027-01-05');
    expect(parse('14/12')).toBe('2026-12-14');
  });

  it('keeps a passed yearless date in this year when past dates are allowed', () => {
    const today = new Date(2026, 11, 14, 12, 0, 0);
    expect(parseDueDateInput('10/12', today, 'en', {}, { allowPast: true })).toBe('2026-12-10');
    expect(parseDueDateInput('20 Dec', today, 'en', {}, { allowPast: true })).toBe('2026-12-20');
  });

  it('reads month names in the UI language and Arabic digits', () => {
    expect(parse('20 déc.', 'fr')).toBe('2026-12-20');
    expect(parse('3 janvier', 'fr')).toBe('2027-01-03');
    expect(parse('٢٠/١٢')).toBe('2026-12-20');
    expect(parse('٢٠ ديسمبر', 'ar-u-nu-latn')).toBe('2026-12-20');
  });

  it.each([
    '',
    '   ',
    'soon',
    '31/02/2027',
    '2026-13-01',
    '32/1',
    '20 Ju',
    '20 Foo',
    '+',
    '-3d',
    '+3m',
  ])('rejects %j', (raw) => {
    expect(parse(raw)).toBeNull();
  });
});
