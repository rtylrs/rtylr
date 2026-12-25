import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { markupLikeText } from '../../../../../test/typedText';
import { initTestI18n } from '../testing/i18n';
import { OrderProgress } from './OrderProgress';

const LABEL = { en: 'Reason: ', ar: 'السبب: ', fr: 'Motif : ' };
const TYPED = ['Out of bread', ...markupLikeText('reason', 'reason')];

describe.each(['en', 'ar', 'fr'] as const)('the reason an order was cancelled, in %s', (lang) => {
  it.each(TYPED)('shows %s as typed', async (reason) => {
    await initTestI18n(lang);
    render(<OrderProgress ticket={{ status: 'cancelled', cancelReason: reason }} venue="Acme" />);
    const line = screen.getByRole('alert').querySelectorAll('p')[1];
    expect(line.textContent).toBe(`${LABEL[lang]}${reason}`);
    expect([...line.querySelectorAll('*')].map((el) => [el.tagName, el.textContent])).toEqual([
      ['BDI', reason],
    ]);
  });
});
