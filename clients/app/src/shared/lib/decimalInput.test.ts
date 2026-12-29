import { describe, expect, it } from 'vitest';
import { latinDigits, plainDecimal } from './decimalInput';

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

describe('latinDigits', () => {
  it('converts both Arabic digit sets and leaves the marks for the caller to read', () => {
    expect(latinDigits('١٬٢٣٤٫٥٠')).toBe('1٬234٫50');
    expect(latinDigits('۱۲ kg')).toBe('12 kg');
  });
});
