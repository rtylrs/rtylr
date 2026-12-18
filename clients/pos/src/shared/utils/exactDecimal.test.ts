import { describe, expect, it } from 'vitest';
import { add, ceilTo, compare, div, floorTo, fromAmount, mul, parseDecimal, sub } from './exactDecimal';

describe('exactDecimal', () => {
  it('reads plain decimals only', () => {
    expect(parseDecimal('89500')).toEqual({ n: 89500n, d: 1n });
    expect(parseDecimal(' 0.3075 ')).toEqual({ n: 123n, d: 400n });
    for (const bad of ['', '-1', '1e3', '1.', '.5', 'abc', '1,000']) {
      expect(parseDecimal(bad)).toBeNull();
    }
  });

  it('values 1,000,000 lira at 89,500 exactly', () => {
    const lira = fromAmount(1_000_000, 2)!;
    const rate = parseDecimal('89500')!;
    const dollars = div(lira, rate);
    expect(dollars).toEqual({ n: 2000n, d: 179n });
    // $11.17318..., so $1.17 is the most change a $10 sale can give back.
    expect(floorTo(sub(dollars, fromAmount(10, 2)!), 2)).toBe(1.17);
    expect(ceilTo(sub(dollars, fromAmount(10, 2)!), 2)).toBe(1.18);
  });

  it('keeps 0.1 + 0.2 exact', () => {
    const sum = add(fromAmount(0.1, 2)!, fromAmount(0.2, 2)!);
    expect(compare(sum, fromAmount(0.3, 2)!)).toBe(0);
    expect(compare(mul(sum, parseDecimal('3')!), parseDecimal('0.9')!)).toBe(0);
  });

  it('rounds negatives toward the right side', () => {
    const minus = sub(fromAmount(1, 2)!, fromAmount(1.005, 3)!);
    expect(floorTo(minus, 2)).toBe(-0.01);
    expect(ceilTo(minus, 2)).toBe(0);
  });
});
