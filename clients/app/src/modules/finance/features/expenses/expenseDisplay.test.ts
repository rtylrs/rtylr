import { describe, expect, it } from 'vitest';
import { formatExact } from './expenseDisplay';

describe('formatExact', () => {
  it('keeps the third decimal of an Iraqi dinar, as the server does', () => {
    expect(formatExact(1250.125, 'IQD')).toMatch(/1,250\.125$/);
  });

  it('keeps two decimals for a currency with two or none', () => {
    expect(formatExact(5, 'USD')).toBe('$5.00');
    expect(formatExact(5, 'JPY')).toBe('¥5.00');
  });

  it('writes a code that is not a currency as it came', () => {
    expect(formatExact(5, 'LIRA')).toBe('LIRA 5.00');
    expect(formatExact(5, '')).toBe('5.00');
  });
});
