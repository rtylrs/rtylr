import { describe, expect, it } from 'vitest';
import { formatRate, normalizeRate } from './rate';

describe('normalizeRate', () => {
  it('accepts what a manager types in any of the three languages', () => {
    expect(normalizeRate('89500')).toBe('89500');
    expect(normalizeRate(' 89 500 ')).toBe('89500');
    expect(normalizeRate('0,3075')).toBe('0.3075');
    expect(normalizeRate('٨٩٥٠٠')).toBe('89500');
    expect(normalizeRate('٠٫٣٠٧٥')).toBe('0.3075');
  });

  it('refuses what the API would refuse', () => {
    for (const input of [
      '',
      '0',
      '0.000',
      '-5',
      '1e5',
      '1.',
      '.5',
      '1.12345678901',
      '123456789012345',
      'abc',
    ]) {
      expect(normalizeRate(input)).toBeNull();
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
});
