import fs from 'node:fs';
import path from 'node:path';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

const save = vi.hoisted(() => vi.fn());
vi.mock('../data/queries', async (importOriginal) => {
  const mutation = () => ({ mutate: save, isPending: false });
  return {
    ...(await importOriginal<typeof import('../data/queries')>()),
    usePipelines: () => ({ data: [], isPending: false }),
    useReps: () => ({ data: [] }),
    useDealList: () => ({ data: undefined }),
    useCreateDeal: mutation,
    useUpdateDeal: mutation,
    useWinDeal: mutation,
    useCreateContract: mutation,
    useUpdateContract: mutation,
    useCreateLead: mutation,
    useUpdateLead: mutation,
    useConvertLead: mutation,
  };
});
vi.mock('./common', () => ({ RepPicker: () => null }));

import ContractModal from './ContractModal';
import { DealFormModal, WinDealModal } from './DealModals';
import LeadFormModal from './LeadFormModal';
import { ConvertLeadModal } from './LeadModals';

const locales = path.resolve(__dirname, '../../../locales');
const wordsOf = (lang: string) =>
  JSON.parse(fs.readFileSync(path.join(locales, lang, 'crmSales.json'), 'utf8'));
type Words = ReturnType<typeof wordsOf>;

const deal = { id: '7', title: 'Care plan', value: '120.00', billing: 'monthly' };
const lead = { id: '3', companyName: 'Cedar', value: '120.00' };
const onClose = vi.fn();

const windows = [
  {
    name: 'the deal form',
    open: () => render(<DealFormModal open deal={deal} onClose={onClose} />),
    field: (words: Words) => words.dealForm.monthlyValue,
    button: (words: Words) => words.common.save,
    saved: () => save.mock.calls[0][0].deal.value,
  },
  {
    name: 'winning a deal',
    open: () => render(<WinDealModal open deal={deal} onClose={onClose} />),
    field: (words: Words) => words.fields.value,
    button: (words: Words) => words.win.action,
    saved: () => save.mock.calls[0][0].contract.value,
  },
  {
    name: 'the contract form',
    open: () => render(<ContractModal open deal={deal} onClose={onClose} />),
    field: (words: Words) => words.fields.value,
    button: (words: Words) => words.common.save,
    saved: () => save.mock.calls[0][0].value,
  },
  {
    name: 'the lead form',
    open: () => render(<LeadFormModal open lead={lead} onClose={onClose} />),
    field: (words: Words) => words.fields.estimatedValue,
    button: (words: Words) => words.common.save,
    saved: () => save.mock.calls[0][0].lead.value,
  },
  {
    name: 'converting a lead',
    open: () =>
      render(<ConvertLeadModal open lead={lead} onClose={onClose} onConverted={vi.fn()} />),
    field: (words: Words) => words.fields.value,
    button: (words: Words) => words.convert.title,
    saved: () => save.mock.calls[0][0].deal.value,
  },
];

describe.each(['en', 'ar', 'fr'])('typing an amount in %s', (lang) => {
  const words = wordsOf(lang);
  beforeAll(() => initTestI18nFrom(locales, lang));
  beforeEach(() => save.mockClear());
  afterEach(cleanup);

  describe.each(windows)('in $name', ({ open, field, button, saved }) => {
    const type = (value: string) => {
      open();
      fireEvent.change(screen.getByLabelText(field(words)), { target: { value } });
      fireEvent.click(screen.getByRole('button', { name: button(words) }));
    };

    it.each([
      ['8,50', '8.50'],
      ['1,500,000', '1500000.00'],
      ['1.500,50', '1500.50'],
      ['1\u202f500,50', '1500.50'],
      ['٨٫٥٠', '8.50'],
    ])('saves %s as %s', (typed, read) => {
      type(typed);
      expect(save).toHaveBeenCalledTimes(1);
      expect(saved()).toBe(read);
    });

    it(`${lang === 'fr' ? 'refuses' : 'saves'} 1,500, which French reads two ways`, () => {
      type('1,500');
      if (lang === 'fr') {
        expect(screen.getByRole('alert')).toHaveTextContent(words.leadForm.badAmount);
        expect(save).not.toHaveBeenCalled();
      } else {
        expect(saved()).toBe('1500.00');
      }
    });

    it.each(['1.500', '8,5000', '2k'])('says so and saves nothing for %s', (typed) => {
      type(typed);
      expect(screen.getByRole('alert')).toHaveTextContent(words.leadForm.badAmount);
      expect(save).not.toHaveBeenCalled();
    });

    it('takes the message away once the amount is corrected', () => {
      type('1.500');
      const input = screen.getByLabelText(field(words));
      fireEvent.change(input, { target: { value: '1500' } });
      fireEvent.click(screen.getByRole('button', { name: button(words) }));
      expect(screen.queryByRole('alert')).toBeNull();
      expect(saved()).toBe('1500.00');
    });

    it('goes to the refused field, each time Save is pressed', () => {
      const shown = vi.fn();
      // The test browser has no scrolling of its own.
      Element.prototype.scrollIntoView = function (this: Element) {
        shown(this.textContent);
      };
      onTestFinished(() => {
        Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
      });
      type('1.500');
      const input = screen.getByLabelText(field(words));
      expect(input).toHaveFocus();
      expect(shown).toHaveBeenLastCalledWith(words.leadForm.badAmount);
      const saveButton = screen.getByRole('button', { name: button(words) });
      saveButton.focus();
      fireEvent.click(saveButton);
      expect(input).toHaveFocus();
      expect(shown).toHaveBeenCalledTimes(2);
    });
  });
});
