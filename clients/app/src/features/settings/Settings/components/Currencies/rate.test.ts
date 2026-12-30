import { describe, expect, it } from 'vitest';
import { describeRate, formatRate, normalizeRate, normalizeRateGap } from './rate';

describe('normalizeRate', () => {
  it('reads a comma as the thousands separator in English', () => {
    expect(normalizeRate('89500', 'en')).toBe('89500');
    expect(normalizeRate('90,000', 'en')).toBe('90000');
    expect(normalizeRate('1,234,567.25', 'en')).toBe('1234567.25');
    expect(normalizeRate(' 89 500 ', 'en')).toBe('89500');
    expect(normalizeRate('0.3075', 'en')).toBe('0.3075');
  });

  it('reads a comma as the decimal point in French', () => {
    expect(normalizeRate('0,3075', 'fr')).toBe('0.3075');
    expect(normalizeRate('89\u202f500', 'fr')).toBe('89500');
    expect(normalizeRate('89 500,5', 'fr')).toBe('89500.5');
  });

  it('reads Arabic digits and separators', () => {
    expect(normalizeRate('٩٠٬٠٠٠', 'ar')).toBe('90000');
    expect(normalizeRate('٨٩٥٠٠', 'ar')).toBe('89500');
    expect(normalizeRate('٠٫٣٠٧٥', 'ar')).toBe('0.3075');
    expect(normalizeRate('0.31', 'ar')).toBe('0.31');
  });

  it('refuses a separator it would have to guess about', () => {
    expect(normalizeRate('0,3075', 'en')).toBeNull();
    expect(normalizeRate('90,00', 'en')).toBeNull();
    expect(normalizeRate('0.3075', 'fr')).toBeNull();
    expect(normalizeRate('1.5.5', 'en')).toBeNull();
    expect(normalizeRate('1.5,5', 'en')).toBeNull();
  });

  it('refuses what the API would refuse', () => {
    for (const input of [
      '',
      '0',
      '0.000',
      '-5',
      '1e5',
      '1d5',
      '1g5',
      '1.',
      '.5',
      '1.12345678901',
      '123456789012345',
      'abc',
    ]) {
      expect(normalizeRate(input, 'en')).toBeNull();
    }
  });
});

describe('formatRate', () => {
  it('groups digits per locale and keeps every decimal the API sent', () => {
    expect(formatRate('89500', 'en')).toBe('89,500');
    expect(formatRate('0.3075311234', 'en')).toBe('0.3075311234');
    expect(formatRate('96557.542929', 'fr')).toMatch(/^96\s557,542929$/u);
    expect(formatRate('12345678901234.5', 'en')).toBe('12,345,678,901,234.5');
  });

  it('writes the decimals in the same digits as the whole part', () => {
    expect(formatRate('0.3075', 'ar-EG')).toBe('٠٫٣٠٧٥');
    expect(formatRate('89500.25', 'ar-EG')).toBe('٨٩٬٥٠٠٫٢٥');
  });

  it('reads back what it shows', () => {
    for (const locale of ['en', 'fr', 'ar-EG']) {
      expect(normalizeRate(formatRate('89500.25', locale), locale)).toBe('89500.25');
    }
  });
});

describe('describeRate', () => {
  const read = (typed: string, code: string, locale: string): string[] =>
    describeRate(normalizeRate(typed, locale) ?? '', 'USD', code, locale).map((line) =>
      line.replace(/[\u00a0\u202f]/g, ' ')
    );

  it('tells a French decimal comma from a thousands separator', () => {
    expect(read('89,500', 'LBP', 'fr')).toEqual(['1 USD = 89,5 LBP', '100 USD = 8 950 LBP']);
    expect(read('89500', 'LBP', 'fr')).toEqual(['1 USD = 89 500 LBP', '100 USD = 8 950 000 LBP']);
    expect(read('1,234', 'LBP', 'fr')).toEqual(['1 USD = 1,234 LBP', '100 USD = 123,4 LBP']);
    expect(read('1 234', 'LBP', 'fr')).toEqual(['1 USD = 1 234 LBP', '100 USD = 123 400 LBP']);
    expect(read('0,925', 'EUR', 'fr')).toEqual(['1 USD = 0,925 EUR', '100 USD = 92,5 EUR']);
    expect(read('0,3075', 'KWD', 'fr')).toEqual(['1 USD = 0,3075 KWD', '100 USD = 30,75 KWD']);
  });

  it('reads the same text in English as a whole number', () => {
    expect(read('89,500', 'LBP', 'en')).toEqual(['1 USD = 89,500 LBP', '100 USD = 8,950,000 LBP']);
    expect(read('1,234', 'KWD', 'en')).toEqual(['1 USD = 1,234 KWD', '100 USD = 123,400 KWD']);
    expect(read('1.234', 'KWD', 'en')).toEqual(['1 USD = 1.234 KWD', '100 USD = 123.4 KWD']);
  });

  it('keeps every digit of the longest rate', () => {
    expect(read('12345678901234.0123456789', 'LBP', 'en')).toEqual([
      '1 USD = 12,345,678,901,234.0123456789 LBP',
      '100 USD = 1,234,567,890,123,401.23456789 LBP',
    ]);
  });
});

describe('normalizeRateGap', () => {
  it('preserves exact percentages from zero to the storage limit', () => {
    expect(normalizeRateGap('0.00', 'en')).toBe('0.00');
    expect(normalizeRateGap('٠٫٠١', 'ar')).toBe('0.01');
    expect(normalizeRateGap('999,99', 'fr')).toBe('999.99');
    expect(normalizeRateGap('۲٫۵۰', 'ar')).toBe('2.50');
  });

  it('rejects misplaced separators and excessive precision without rounding', () => {
    expect(normalizeRateGap('2,5', 'en')).toBeNull();
    expect(normalizeRateGap('2.5', 'fr')).toBeNull();
    for (const invalid of ['', '1.234', '1e2', '-1', '1 2', '1000', '1.2.3', '1,000', '١٬٢']) {
      expect(normalizeRateGap(invalid, 'en')).toBeNull();
    }
  });
});
