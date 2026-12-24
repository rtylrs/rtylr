import { describe, it, expect } from 'vitest';
import { minorToMajor, formatMoney } from './money';

describe('minorToMajor', () => {
  it('divides hundredths by 100', () => {
    expect(minorToMajor(1000)).toBe(10);
    expect(minorToMajor(5050)).toBe(50.5);
  });

  it('returns 0 for 0 input', () => {
    expect(minorToMajor(0)).toBe(0);
  });

  it('handles negative amounts', () => {
    expect(minorToMajor(-100)).toBe(-1);
  });
});

describe('formatMoney', () => {
  it('formats USD cents as a dollar string', () => {
    expect(formatMoney(100, 'USD')).toBe('$1.00');
  });

  it('reads JPY as hundredths and shows no decimals', () => {
    expect(formatMoney(49300, 'JPY')).toBe('¥493');
  });

  it('defaults to USD when currency is omitted', () => {
    expect(formatMoney(100)).toContain('$');
  });

  it('falls back to a plain string when locale is invalid', () => {
    const result = formatMoney(100, 'USD', 'INVALID_LOCALE_XYZ' as string);
    expect(result).toContain('1.00');
  });

  it('formats large amounts with correct scaling', () => {
    expect(formatMoney(100000, 'USD')).toBe('$1,000.00');
  });
});
