import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { i18next } from '@voxire/i18n';
import CurrencyInput from './CurrencyInput';
import { initTestI18n } from '../testing/i18n';

let minor = 0;
const Harness: React.FC<{ currency?: string; start?: number }> = ({
  currency = 'USD',
  start = 0,
}) => {
  const [value, setValue] = React.useState(start);
  minor = value;
  return <CurrencyInput value={value} currency={currency} onChange={setValue} />;
};
const field = () => screen.getByRole<HTMLInputElement>('textbox');
const reading = () => document.getElementById(field().getAttribute('aria-describedby') ?? '');

beforeAll(async () => {
  await initTestI18n('en');
});

afterEach(async () => {
  await i18next.changeLanguage('en');
});

const SAME_EVERYWHERE: [text: string, major: number][] = [
  ['1,500,000', 1500000],
  ['1.500.000', 1500000],
  ['1,234,567', 1234567],
  ['1.234.567', 1234567],
  ['1,234,567.89', 1234567.89],
  ['1.234.567,89', 1234567.89],
  ['1 500 000', 1500000],
  ['1\u202F234\u202F567', 1234567],
  ['1\u00A0234\u00A0567.89', 1234567.89],
  ['١٬٥٠٠٬٠٠٠', 1500000],
  ['١٬٢٣٤٬٥٦٧٫٨٩', 1234567.89],
  ['١،٥٠٠،٠٠٠', 1500000],
  ['-1,500,000', -1500000],
  ['USD -1,500,000', -1500000],
  ['12,34,567', 1234567],
  // The decimal mark typed again by mistake does not turn cents into units.
  ['1,234,567.89.', 1234567.89],
];

describe.each(['en', 'ar', 'fr', 'de'])('an amount with thousands signs in %s', (locale) => {
  it.each(SAME_EVERYWHERE)('reads %s as %d, typed or pasted', async (text, major) => {
    await i18next.changeLanguage(locale);
    const user = userEvent.setup();
    const { unmount } = render(<Harness />);
    await user.type(field(), text);
    expect(minor).toBe(Math.round(major * 100));
    unmount();

    render(<Harness />);
    await user.click(field());
    await user.paste(text);
    expect(minor).toBe(Math.round(major * 100));
  });
});

const SLIPS: [locales: string[], text: string, fils: number][] = [
  [['en', 'ar', 'fr', 'de'], '1,234.56.', 1234560],
  [['en', 'ar', 'fr', 'de'], '1.234,56,', 1234560],
  [['en', 'ar', 'fr', 'de'], '12,50,', 12500],
  [['en', 'ar', 'fr', 'de'], '12.50.', 12500],
  [['en', 'ar', 'fr', 'de'], '12.50,', 12500],
  [['en', 'ar', 'fr', 'de'], '12,50.', 12500],
  [['en', 'ar', 'fr', 'de'], '1,234,567.89,', 1234567890],
  [['en', 'ar'], '12.500.', 12500],
  [['fr', 'de'], '12,500,', 12500],
  [['en', 'ar', 'fr', 'de'], '1,,5', 1500],
  [['en', 'ar', 'fr', 'de'], '1..5', 1500],
  [['en', 'ar'], '12..345', 12345],
  [['fr', 'de'], '12,,345', 12345],
  [['en', 'ar', 'fr', 'de'], '1,234.56..', 1234560],
  [['en', 'ar', 'fr', 'de'], '1,234.5,6', 1234560],
  [['en', 'ar', 'fr', 'de'], '1.234,5.6', 1234560],
];

describe.each(SLIPS)('a separator typed by mistake', (locales, text, fils) => {
  it.each(locales)(`does not change the amount: %s "${text}"`, async (locale) => {
    await i18next.changeLanguage(locale);
    render(<Harness currency="KWD" />);
    fireEvent.change(field(), { target: { value: text } });
    expect(minor).toBe(fils);
  });
});

describe('each step while typing an amount', () => {
  // What the field says it read after each key. Empty when only digits are there.
  const FOREIGN = ['', '1.00', '1.50', '1.50', '1,500.00', '1,500.00', '15,000.00', '150,000.00'];
  const OWN = ['', '', '', '', '1.50', '1.50', '15,000.00', '150,000.00'];

  it.each([
    ['en', '1,500,000', [...FOREIGN, '1,500,000.00']],
    ['de', '1.500.000', [...FOREIGN, '1,500,000.00']],
    ['fr', '1,500,000', [...OWN, '1,500,000.00']],
  ])('says in %s how it reads each step of %s', async (locale, text, readings) => {
    await i18next.changeLanguage(locale);
    const user = userEvent.setup();
    render(<Harness />);
    let before = 0;
    for (const [index, key] of [...text].entries()) {
      await user.type(field(), key);
      expect(field()).toHaveValue(text.slice(0, index + 1));
      const said = readings[index];
      if (said) {
        expect(reading()).toHaveTextContent(`$${said}`);
        expect(minor).toBe(Number(said.replace(/,/g, '')) * 100);
      } else {
        expect(reading()).toBeEmptyDOMElement();
      }
      expect(minor, 'typing on never makes it smaller').toBeGreaterThanOrEqual(before);
      before = minor;
    }
    expect(minor).toBe(150000000);
  });
});

describe('what the field says about text people read two ways', () => {
  afterEach(async () => {
    await initTestI18n('en');
  });

  it.each([
    ['en', 'Read as $1,234.00'],
    ['ar', 'تُقرأ $1,234.00'],
    ['fr', 'Lu comme $1.23'],
  ])('says it in %s, and still after the field is left', async (locale, words) => {
    await initTestI18n(locale);
    render(<Harness />);
    fireEvent.change(field(), { target: { value: '1,234' } });
    expect(reading()).toHaveTextContent(words);
    expect(reading()).toHaveAttribute('aria-live', 'polite');
    fireEvent.blur(field());
    expect(reading()).toHaveTextContent(words);
    fireEvent.change(field(), { target: { value: '12' } });
    expect(reading()).toBeEmptyDOMElement();
  });

  it.each([
    ['en', '1234.50'],
    ['en', '1 234.50'],
    ['fr', '1234,50'],
    ['ar', '١٬٢٣٤٫٥٠'],
  ])('says nothing in %s about %s', async (locale, text) => {
    await i18next.changeLanguage(locale);
    render(<Harness />);
    fireEvent.change(field(), { target: { value: text } });
    expect(minor).toBe(123450);
    expect(reading()).toBeEmptyDOMElement();
  });
});
