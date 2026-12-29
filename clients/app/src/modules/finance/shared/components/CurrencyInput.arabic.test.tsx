import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { i18next } from '@voxire/i18n';
import CurrencyInput from './CurrencyInput';
import { initTestI18n } from '../testing/i18n';

let minor = 0;
const Harness: React.FC<{ currency?: string }> = ({ currency = 'USD' }) => {
  const [value, setValue] = React.useState(0);
  minor = value;
  return <CurrencyInput value={value} currency={currency} onChange={setValue} />;
};

beforeAll(async () => {
  await initTestI18n('en');
});

afterEach(async () => {
  await i18next.changeLanguage('en');
});

const AMOUNTS: [typed: string, major: number][] = [
  ['٢٥٫٥٠', 25.5],
  ['25٫50', 25.5],
  ['۲۵٫۵۰', 25.5],
  ['٢٥.٥٠', 25.5],
  ['٢٥', 25],
  // The Arabic marks mean one thing each, whatever number of digits follows.
  ['٢٥٫٥٠٠', 25.5],
  ['١٬٢٣٤', 1234],
  ['١٬٢٣٤٫٥٠', 1234.5],
  ['١٬٢٣٤٬٥٦٧٫٨٩', 1234567.89],
  // The comma of an Arabic keyboard follows the rules of any other comma.
  ['٢٥،٥٠', 25.5],
  ['-٢٥٫٥٠', -25.5],
];

describe('CurrencyInput with an Arabic or Persian keyboard', () => {
  describe.each(['en', 'ar', 'fr'])('in %s', (locale) => {
    it.each(AMOUNTS)('reads %s as %d, typed or pasted', async (text, major) => {
      await i18next.changeLanguage(locale);
      const user = userEvent.setup();
      const { unmount } = render(<Harness />);
      await user.type(screen.getByRole('textbox'), text);
      expect(minor).toBe(Math.round(major * 100));
      await user.tab();
      expect(screen.getByRole('textbox')).toHaveValue(
        locale === 'fr' ? String(major).replace('.', ',') : String(major)
      );
      unmount();

      render(<Harness />);
      await user.click(screen.getByRole('textbox'));
      await user.paste(text);
      expect(minor).toBe(Math.round(major * 100));
    });
  });

  it.each(['en', 'ar'])(
    'reads a comma after a lone zero as a decimal mark in %s',
    async (locale) => {
      await i18next.changeLanguage(locale);
      const amounts: [typed: string, fils: number][] = [
        ['0,125', 125],
        ['-0,125', -125],
        ['٠،١٢٥', 125],
        ['1,125', 1125000],
        ['10,125', 10125000],
      ];
      for (const [typed, fils] of amounts) {
        const { unmount } = render(<Harness currency="KWD" />);
        fireEvent.change(screen.getByRole('textbox'), { target: { value: typed } });
        expect(minor, typed).toBe(fils);
        unmount();
      }
    }
  );

  it('keeps the digits as typed until the field is left, so the cursor does not jump', () => {
    render(<Harness />);
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: '٢٥٫٥٠' } });
    expect(input).toHaveValue('٢٥٫٥٠');
    fireEvent.blur(input);
    expect(input).toHaveValue('25.5');
  });

  it.each(['en', 'ar', 'fr'])(
    'drops a currency abbreviation together with its dots in %s',
    async (locale) => {
      await i18next.changeLanguage(locale);
      const amounts: [pasted: string, major: number][] = [
        ['ل.ل. ١٬٥٠٠', 1500],
        ['ل.ل.١٬٥٠٠', 1500],
        ['د.ك. ٢٥٫٥٠٠', 25.5],
        ['٢٥٫٥٠ ر.س.', 25.5],
        ['1.', 1],
        ['12.50', 12.5],
      ];
      for (const [pasted, major] of amounts) {
        const { unmount } = render(<Harness />);
        fireEvent.change(screen.getByRole('textbox'), { target: { value: pasted } });
        expect(minor, pasted).toBe(major * 100);
        unmount();
      }
    }
  );
});
