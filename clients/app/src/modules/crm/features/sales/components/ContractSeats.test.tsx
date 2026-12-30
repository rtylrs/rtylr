import fs from 'node:fs';
import path from 'node:path';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

const create = vi.hoisted(() => vi.fn());
vi.mock('../data/queries', () => ({
  useCreateContract: () => ({ mutate: create, isPending: false }),
  useUpdateContract: () => ({ mutate: vi.fn(), isPending: false }),
  useDealList: () => ({ data: undefined }),
}));

import ContractModal from './ContractModal';

const locales = path.resolve(__dirname, '../../../locales');

describe.each(['en', 'ar', 'fr'])('typing the seats of a contract in %s', (lang) => {
  const words = JSON.parse(fs.readFileSync(path.join(locales, lang, 'crmSales.json'), 'utf8'));
  beforeAll(() => initTestI18nFrom(locales, lang));
  beforeEach(() => create.mockClear());
  afterEach(cleanup);

  const type = (value: string) => {
    render(
      <ContractModal
        open
        deal={{ id: '7', title: 'Care plan', value: '120.00' }}
        onClose={vi.fn()}
      />
    );
    fireEvent.change(screen.getByLabelText(words.fields.seats), { target: { value } });
    fireEvent.click(screen.getByRole('button', { name: words.common.save }));
  };

  it.each([
    ['12', 12],
    ['1,500,000', 1500000],
    ['٥', 5],
    ['', 1],
  ])('saves "%s" as %i', (typed, seats) => {
    type(typed);
    expect(create.mock.calls[0][0].seats).toBe(seats);
  });

  it(`${lang === 'fr' ? 'refuses' : 'saves'} 1,500, which French reads two ways`, () => {
    type('1,500');
    if (lang === 'fr') {
      expect(screen.getByRole('alert')).toHaveTextContent(words.contracts.badSeats);
      expect(create).not.toHaveBeenCalled();
    } else {
      expect(create.mock.calls[0][0].seats).toBe(1500);
    }
  });

  it.each(['0', '2,5', '2.5', '-3', 'ten', '2147483648'])(
    'says so and saves nothing for %s',
    (typed) => {
      type(typed);
      expect(words.contracts.badSeats).toBeTruthy();
      expect(screen.getByRole('alert')).toHaveTextContent(words.contracts.badSeats);
      expect(create).not.toHaveBeenCalled();
    }
  );
});
