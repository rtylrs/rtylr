import { describe, expect, it } from 'vitest';
import { plainDecimal } from './decimalInput';

describe('plainDecimal', () => {
  it.each([
    [' 3.25 ', '3.25'],
    ['3,25', '3.25'],
    ['٨٩٥٠٠', '89500'],
    ['۸۹۵۰۰', '89500'],
    ['٣٫٢٥', '3.25'],
  ])('reads %s as %s', (typed, plain) => {
    expect(plainDecimal(typed)).toBe(plain);
  });

  it('leaves text that is not one number for the caller to refuse', () => {
    expect(plainDecimal('1,234,5')).toBe('1.234,5');
    expect(plainDecimal('abc')).toBe('abc');
  });
});
