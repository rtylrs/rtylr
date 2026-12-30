import path from 'node:path';
import { fireEvent, render, screen, within } from '@testing-library/react';
import i18n from 'i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import RecipeCard from './RecipeCard';

const mocks = vi.hoisted(() => ({
  mutate: vi.fn(),
  recipe: {
    data: {
      productId: '10',
      version: 3,
      lines: [
        { ingredientProductId: '11', ingredientName: 'Milk', ingredientUnit: 'l', quantity: 0.2 },
      ],
    },
  },
  products: { data: { products: [{ id: '13', name: 'Coffee beans', unit: 'kg' }] } },
}));
vi.mock('../useRecipe', async (importActual) => ({
  ...(await importActual<typeof import('../useRecipe')>()),
  useRecipe: () => mocks.recipe,
  useSaveRecipe: () => ({ mutate: mocks.mutate, isPending: false }),
}));
vi.mock('../useProducts', () => ({ useProducts: () => mocks.products }));

describe.each(['en', 'ar', 'fr'])('recipe quantities in %s', (language) => {
  const text = (key: string, values?: object) => i18n.t(`erp.products.recipe.${key}`, values);
  const milk = () => screen.getByRole('textbox', { name: text('quantityOf', { name: 'Milk' }) });
  const type = (field: HTMLElement, value: string) =>
    fireEvent.change(field, { target: { value } });

  beforeEach(async () => {
    vi.clearAllMocks();
    await initTestI18nFrom(path.resolve(__dirname, '../../../locales'), language, [
      path.resolve(__dirname, '../../../../../locales'),
    ]);
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);
  });

  it.each([
    ['0,125', 0.125],
    ['0.125', 0.125],
    ['1,5', 1.5],
    ['1.500', 1.5],
    ['1.500,5', 1500.5],
    ['٠٫٢٥', 0.25],
    ['1 500', 1500],
  ])('saves %s as %d', (typed, quantity) => {
    type(milk(), typed);
    fireEvent.click(screen.getByRole('button', { name: text('save') }));
    expect(mocks.mutate.mock.calls[0]?.[0].lines).toEqual([
      { ingredientProductId: '11', quantity },
    ]);
  });

  // The recipe read this as 1.5 until now, so 1500 would be a thousand times more without a word.
  it.each(['1,500', '12,500', '١,٥٠٠', '١،٥٠٠'])(
    'asks what %s means in every language',
    (typed) => {
      type(milk(), typed);
      expect(milk()).toHaveAccessibleDescription(i18n.t('common.typedNumber.twoWays'));
      expect(screen.getByRole('button', { name: text('save') })).toBeDisabled();
    }
  );

  it.each(['', '0', '1.2345', '1234,500', '2k'])(
    'refuses %j and says why at the field',
    (typed) => {
      type(milk(), typed);
      expect(milk()).toHaveAccessibleDescription(text('errors.invalidQuantity'));
      expect(screen.getByRole('button', { name: text('save') })).toBeDisabled();
    }
  );

  it('reads the quantity of a new ingredient the same way', () => {
    const quantity = screen.getByRole('textbox', { name: text('quantity') });
    fireEvent.change(screen.getByRole('combobox'), { target: { value: '13' } });
    expect(quantity).not.toHaveAccessibleDescription();
    type(quantity, '1,2345');
    expect(quantity).toHaveAccessibleDescription(text('errors.invalidQuantity'));
    expect(screen.getByRole('button', { name: text('add') })).toBeDisabled();
    type(quantity, '0,018');
    fireEvent.click(screen.getByRole('button', { name: text('add') }));
    const [, added] = screen.getAllByTestId('recipe-line');
    if (!added) throw new Error('not added');
    expect(within(added).getByRole('textbox')).toHaveValue('0,018');
    fireEvent.click(screen.getByRole('button', { name: text('save') }));
    expect(mocks.mutate.mock.calls[0]?.[0].lines[1]).toEqual({
      ingredientProductId: '13',
      quantity: 0.018,
    });
  });
});
