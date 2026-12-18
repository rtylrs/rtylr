import { describe, expect, it } from 'vitest';
import { resolveMinorUnits, valueAtRate } from './minorUnits';

describe('valueAtRate', () => {
  // The same cases as the server's ToBase, so the preview and the saved value agree.
  it.each([
    ['an exact amount', 89_500_000, '89500', 2, '1000.00'],
    ['a rounded amount', 100_000, '89500', 2, '1.12'],
    ['half a dollar', 44_750, '89500', 2, '0.50'],
    ['dinars into dollars', 1, '0.307', 2, '3.26'],
    ['dollars into dinars', 10, '3.25', 3, '3.077'],
    ['half a cent', 0.005, '1', 2, '0.01'],
    ['no decimals', 10, '3', 0, '3'],
  ])('divides %s as the server does', (_name, paid, rate, units, value) => {
    expect(valueAtRate(paid, rate, units)).toBe(value);
  });

  it.each([
    [0.207, '0.92', 2, '0.23'],
    [0.075, '3', 2, '0.03'],
    [0.411, '1.2', 3, '0.343'],
  ])('keeps the half that floating point loses: %s at %s', (paid, rate, units, value) => {
    expect(valueAtRate(paid, rate, units)).toBe(value);
  });
});

describe('resolveMinorUnits', () => {
  it.each([
    ['USD', 2],
    ['LBP', 2],
    ['KWD', 3],
    ['IQD', 3],
    ['JPY', 0],
  ])('knows the decimals of %s', (code, units) => {
    expect(resolveMinorUnits(code)).toBe(units);
  });
});
