import path from 'node:path';
import { renderHook } from '@testing-library/react';
import { beforeAll, describe, expect, it } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import { useTypedNumber } from './useTypedNumber';

const EMPTY = {
  en: 'Enter a number, or 0 if there is none.',
  ar: 'أدخل رقمًا، أو 0 إن لم يوجد.',
  fr: 'Saisissez un nombre, ou 0 s’il n’y en a pas.',
};

describe.each(['en', 'ar', 'fr'] as const)('useTypedNumber in %s', (language) => {
  beforeAll(() => initTestI18nFrom(path.resolve(__dirname, '../../locales'), language));
  const read = (...args: Parameters<ReturnType<typeof useTypedNumber>>) =>
    renderHook(() => useTypedNumber()).result.current(...args);

  it.each([
    ['8,50', 8.5],
    ['8.50', 8.5],
    ['1500', 1500],
    ['1.500,50', 1500.5],
    ['1,500.50', 1500.5],
    ['٨٫٥٠', 8.5],
    ['0', 0],
  ])('reads %s', (typed, value) => {
    expect(read(typed, { decimals: 2 })).toEqual({ value });
  });

  it.each(['1.500', '1234,500', '-5', '2k', 'abc', '1,2,3'])('refuses %s', (typed) => {
    expect(read(typed, { decimals: 2 })).toEqual({ problem: expect.any(String) });
  });

  it('reads 1,500 as thousands only where a comma cannot be the decimal mark', () => {
    expect(read('1,500', { decimals: 2 })).toEqual(
      language === 'fr'
        ? { problem: '1,500 peut se lire de deux façons. Saisissez 1500 ou 1,5.' }
        : { value: 1500 }
    );
  });

  it('reads no value from an empty field, and refuses one that held a number', () => {
    expect(read(' ', { decimals: 2 })).toEqual({ value: undefined });
    expect(read('', { decimals: 2, saved: 0 })).toEqual({ value: undefined });
    expect(read('', { decimals: 2, saved: 7 })).toEqual({ problem: EMPTY[language] });
  });

  it('keeps a saved number that nobody touched, also one it would not accept', () => {
    expect(read('-3', { decimals: 3, saved: -3 })).toEqual({ value: -3 });
    expect(read('1.234', { decimals: 2, saved: 1.234 })).toEqual({ value: 1.234 });
  });
});
