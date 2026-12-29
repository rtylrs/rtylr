import { afterEach, describe, expect, it, vi } from 'vitest';
import { defaultFilters, filterProblem, isNarrowed, toRequest } from './filters';

const days = { fromDay: '2026-12-14', toDay: '2026-12-15' };
const base = { ...defaultFilters('USD'), ...days };

describe('till History filters', () => {
  afterEach(() => vi.unstubAllEnvs());

  it('starts with the last seven days, today included', () => {
    expect(defaultFilters('USD', new Date(2027, 0, 2, 9))).toMatchObject({
      fromDay: '2026-12-27',
      toDay: '2027-01-02',
      currency: 'USD',
    });
    expect(isNarrowed(base)).toBe(false);
  });

  it('asks for whole days where the reader is, and for nothing it was not told', () => {
    const request = toRequest(base);
    expect(request).toEqual({
      from: new Date(2026, 11, 14).toISOString(),
      to: new Date(2026, 11, 16).toISOString(),
    });
  });

  it.each([
    ['2027-03-28', '2027-03-27T22:00:00.000Z', '2027-03-28T21:00:00.000Z'],
    ['2026-10-24', '2026-10-23T21:00:00.000Z', '2026-10-24T22:00:00.000Z'],
  ])('keeps the whole of %s, when the clocks change in Beirut', (day, from, to) => {
    vi.stubEnv('TZ', 'Asia/Beirut');
    expect(toRequest({ ...base, fromDay: day, toDay: day })).toEqual({ from, to });
  });

  it('sends each filter, amounts in plain digits with their currency', () => {
    expect(
      toRequest({
        ...base,
        locationId: '3',
        kind: 'people',
        person: ' ريم ',
        minAmount: '١٢٫٥',
        maxAmount: '20',
      })
    ).toMatchObject({
      locationId: '3',
      group: 'people',
      person: 'ريم',
      minAmount: '12.5',
      maxAmount: '20',
      currency: 'USD',
    });
    const flagged = toRequest({ ...base, kind: 'flagged' });
    expect(flagged).toMatchObject({ action: 'history.flagged' });
    expect(flagged).not.toHaveProperty('group');
  });

  it('refuses what the server would refuse', () => {
    expect(filterProblem(base)).toBeNull();
    expect(filterProblem({ ...base, toDay: '2026-12-13' })).toBe('days');
    for (const minAmount of ['-5', '+5', '1e3', '5.0001', 'five', '1,000.5', '1234567890123456'])
      expect(filterProblem({ ...base, minAmount })).toBe('amount');
    // A comma before three digits may be a thousands one, or not.
    for (const maxAmount of ['1,000', '900,000', '1,000,000', '٩٠٠,٠٠٠ '])
      expect(filterProblem({ ...base, maxAmount })).toBe('amount');
    for (const minAmount of ['12,5', '12,50', '١٢٫٥', '1.000', '900000'])
      expect(filterProblem({ ...base, minAmount })).toBeNull();
    expect(filterProblem({ ...base, minAmount: '5.01', maxAmount: '5' })).toBe('range');
    expect(filterProblem({ ...base, minAmount: '5', maxAmount: '5.0' })).toBeNull();
    expect(filterProblem({ ...base, minAmount: '0' })).toBeNull();
  });
});
