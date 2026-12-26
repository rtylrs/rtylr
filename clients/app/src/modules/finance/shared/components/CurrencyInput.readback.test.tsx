import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { i18next } from '@voxire/i18n';
import CurrencyInput from './CurrencyInput';
import { initTestI18n } from '../testing/i18n';

let minor = 0;
const Harness: React.FC<{ currency: string; start: number }> = ({ currency, start }) => {
  const [value, setValue] = React.useState(start);
  minor = value;
  return <CurrencyInput value={value} currency={currency} onChange={setValue} />;
};
const field = () => screen.getByRole<HTMLInputElement>('textbox');

beforeAll(async () => {
  await initTestI18n('en');
});

afterEach(async () => {
  await i18next.changeLanguage('en');
});

describe('the amount the field shows itself', () => {
  describe.each(['en', 'ar', 'fr', 'de'])('in %s', (locale) => {
    it.each([
      ['TND', 12345],
      ['TND', 1234567],
      ['TND', 12300],
      ['TND', 125],
      ['USD', 123456],
      ['USD', -1250],
    ])('reads back as the same number: %s %d', async (currency, start) => {
      await i18next.changeLanguage(locale);
      render(<Harness currency={currency} start={start} />);
      fireEvent.change(field(), { target: { value: `${field().value} ` } });
      expect(minor).toBe(start);
    });
  });

  it('is edited in French without becoming a thousand times larger', async () => {
    await i18next.changeLanguage('fr');
    const user = userEvent.setup();
    render(<Harness currency="TND" start={12345} />);
    expect(field()).toHaveValue('12,345');
    await user.type(field(), '{Backspace}6');
    expect(minor).toBe(12346);
  });
});
