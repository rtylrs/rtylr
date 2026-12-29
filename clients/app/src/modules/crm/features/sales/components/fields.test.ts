import { describe, expect, it } from 'vitest';
import { parseAmountInput as parse } from './fields';

const parseAmountInput = (typed: string, language = 'en') => parse(typed, language);

describe('reading a typed CRM amount', () => {
  it.each([
    ['8,50', '8.50'],
    ['8,5', '8.50'],
    ['1500,75', '1500.75'],
    ['0,50', '0.50'],
  ])('takes a comma before one or two last digits as the decimal mark: %s', (typed, read) => {
    expect(parseAmountInput(typed)).toBe(read);
  });

  it.each([
    ['1,500', '1500.00'],
    ['12,500', '12500.00'],
    ['1,500,000', '1500000.00'],
    ['1.500.000', '1500000.00'],
  ])('takes a mark before every three digits as thousands: %s', (typed, read) => {
    expect(parseAmountInput(typed)).toBe(read);
  });

  it.each([
    ['fr', null],
    ['de', null],
    ['en', '1500.00'],
    ['ar', '1500.00'],
  ])('reads 1,500 as thousands only where a comma is never the decimal mark: %s', (lang, read) => {
    expect(parseAmountInput('1,500', lang)).toBe(read);
  });

  it.each([
    ['8,50', '8.50'],
    ['1,500,000', '1500000.00'],
    ['1\u202f500', '1500.00'],
    ['1.500,50', '1500.50'],
    ['1500.50', '1500.50'],
  ])('reads what is clear in French: %s', (typed, read) => {
    expect(parseAmountInput(typed, 'fr')).toBe(read);
  });

  it.each([
    ['1.500,50', '1500.50'],
    ['1,500.50', '1500.50'],
    ['1.234.567,89', '1234567.89'],
    ['1,234,567.89', '1234567.89'],
  ])('reads both ways of writing thousands and decimals: %s', (typed, read) => {
    expect(parseAmountInput(typed)).toBe(read);
  });

  it.each([
    ['a space', '1 500,50'],
    ['the space that does not break', '1\u00a0500,50'],
    ['the narrow French space', '1\u202f500,50'],
    ['spaces around it', '  1500.50 '],
  ])('reads %s', (_, typed) => {
    expect(parseAmountInput(typed)).toBe('1500.50');
  });

  it.each([
    ['٨٫٥٠', '8.50'],
    ['٨،٥٠', '8.50'],
    ['٨,٥٠', '8.50'],
    ['١٬٥٠٠', '1500.00'],
    ['١٬٥٠٠٫٥٠', '1500.50'],
    ['١٬٥٠٠٬٠٠٠', '1500000.00'],
    ['۱۵۰۰٫۵', '1500.50'],
  ])('reads Arabic and Persian digits and marks: %s', (typed, read) => {
    expect(parseAmountInput(typed)).toBe(read);
  });

  it.each([
    ['1500', '1500.00'],
    ['1500.', '1500.00'],
    ['1500.5', '1500.50'],
    ['007', '7.00'],
    ['0', '0.00'],
  ])('still reads a plain amount: %s', (typed, read) => {
    expect(parseAmountInput(typed)).toBe(read);
  });

  it('keeps every digit of an amount too long for a float', () => {
    expect(parseAmountInput('90071992547409931,25')).toBe('90071992547409931.25');
  });

  it.each(['', '   '])('leaves an empty field empty: "%s"', (typed) => {
    expect(parseAmountInput(typed)).toBe('');
  });

  it.each([
    // Three digits after a point: thousands in German, a fraction in English.
    '1.500',
    '8.125',
    '0,125',
    '8,5000',
    // Marks that group nothing.
    '1234,500',
    '12,34,567',
    '1,500,0',
    '1,500,',
    '8.50,25',
    '1,50.25',
    '1٬5',
    '2 5',
    '1.2.3',
    '1,,5',
    // Not one plain amount.
    '-5',
    '2k',
    '1.5M',
    '2 x 5',
    '1e3',
    '$1,500',
    'abc',
    ',',
    '.',
  ])('refuses what it cannot be sure of: %s', (typed) => {
    expect(parseAmountInput(typed)).toBeNull();
  });
});
