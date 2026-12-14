import React from 'react';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import RecipeCard from './RecipeCard';
import { initTestI18n } from '../../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  useRecipe: vi.fn(),
  refetch: vi.fn(),
  mutate: vi.fn(),
  useProducts: vi.fn(),
  toast: { success: vi.fn(), error: vi.fn() },
}));

// Real translations, real quantity parsing and real error mapping: only the
// network hooks are replaced.
vi.mock('../useRecipe', async (importActual) => ({
  ...(await importActual<typeof import('../useRecipe')>()),
  useRecipe: mocks.useRecipe,
  useSaveRecipe: () => ({ mutate: mocks.mutate, isPending: false }),
}));
vi.mock('../useProducts', () => ({ useProducts: mocks.useProducts }));
vi.mock('sonner', () => ({ toast: mocks.toast }));

const latte = {
  productId: '10',
  version: 3,
  updatedAt: '2026-12-14T10:00:00Z',
  lines: [
    {
      ingredientProductId: '11',
      ingredientName: 'Milk',
      ingredientUnit: 'l',
      ingredientTracksInventory: true,
      quantity: 0.2,
    },
    {
      ingredientProductId: '12',
      ingredientName: '',
      ingredientUnit: 'ml',
      ingredientTracksInventory: false,
      quantity: 15,
    },
  ],
};

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.useRecipe.mockReturnValue({
    data: latte,
    isLoading: false,
    isError: false,
    refetch: mocks.refetch,
  });
  mocks.useProducts.mockReturnValue({
    data: {
      products: [
        { id: '10', name: 'Latte', unit: 'cup', trackInventory: false },
        { id: '11', name: 'Milk', unit: 'l', trackInventory: true },
        { id: '13', name: 'Coffee beans', unit: 'kg', trackInventory: true },
      ],
    },
    isLoading: false,
    isError: false,
  });
});

describe('RecipeCard', () => {
  it('shows each ingredient, a deleted one, and one that does not track stock', () => {
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);

    expect(
      screen.getByText(
        'The ingredients used for 1 cup of this product. Selling or wasting it takes these ingredients out of stock instead of the product itself.'
      )
    ).toBeInTheDocument();
    expect(screen.getByRole('textbox', { name: 'Quantity of Milk' })).toHaveValue('0.2');
    expect(screen.getByRole('textbox', { name: 'Quantity of Deleted product' })).toHaveValue('15');
    expect(
      screen.getByText('Stock not tracked, so nothing is taken out for it')
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Save recipe' })).not.toBeInTheDocument();
  });

  it('offers neither the product itself nor an ingredient already listed', () => {
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);

    const options = screen.getAllByRole('option').map((option) => option.textContent);
    expect(options).toEqual(['Choose an ingredient', 'Coffee beans (kg)']);
  });

  it('saves the edited lines against the version it opened', async () => {
    const user = userEvent.setup();
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);

    const milk = screen.getByRole('textbox', { name: 'Quantity of Milk' });
    await user.clear(milk);
    await user.type(milk, '٠٫٢٥');
    await user.click(screen.getByRole('button', { name: 'Remove Deleted product' }));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Ingredient' }), '13');
    await user.type(screen.getByRole('textbox', { name: 'Quantity' }), '0.018');
    await user.click(screen.getByRole('button', { name: 'Add' }));
    await user.click(screen.getByRole('button', { name: 'Save recipe' }));

    expect(mocks.mutate).toHaveBeenCalledWith(
      {
        baseVersion: 3,
        lines: [
          { ingredientProductId: '11', quantity: 0.25 },
          { ingredientProductId: '13', quantity: 0.018 },
        ],
      },
      expect.anything()
    );
  });

  it('will not save a quantity the stock ledger cannot hold', async () => {
    const user = userEvent.setup();
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);

    const milk = screen.getByRole('textbox', { name: 'Quantity of Milk' });
    await user.clear(milk);
    await user.type(milk, '0.0005');

    expect(milk).toHaveAttribute('aria-invalid', 'true');
    expect(
      screen.getByText('Enter a quantity above zero, with up to 3 decimals.')
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Save recipe' })).toBeDisabled();
  });

  it('reloads the recipe and says why when someone saved first', async () => {
    const user = userEvent.setup();
    mocks.mutate.mockImplementation((_input, options: { onError: (error: unknown) => void }) => {
      options.onError(
        Object.assign(new Error('the recipe was changed since it was opened'), { statusCode: 409 })
      );
    });
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);

    await user.click(screen.getByRole('button', { name: 'Remove Milk' }));
    await user.click(screen.getByRole('button', { name: 'Save recipe' }));

    expect(screen.getByRole('alert')).toHaveTextContent(
      'Someone else saved this recipe while you were editing. The latest version is shown now.'
    );
    expect(mocks.refetch).toHaveBeenCalled();
  });

  it('explains a refusal for an ingredient that has its own recipe', async () => {
    const user = userEvent.setup();
    mocks.mutate.mockImplementation((_input, options: { onError: (error: unknown) => void }) => {
      options.onError(
        Object.assign(new Error('an ingredient has its own recipe'), { statusCode: 400 })
      );
    });
    render(<RecipeCard productId="10" productUnit="cup" canEdit />);

    await user.click(screen.getByRole('button', { name: 'Remove Milk' }));
    await user.click(screen.getByRole('button', { name: 'Save recipe' }));

    expect(screen.getByRole('alert')).toHaveTextContent(
      'One of the ingredients has its own recipe. Add the ingredients it is made of instead.'
    );
    expect(mocks.refetch).not.toHaveBeenCalled();
  });

  it('only reads the recipe without the edit permission', () => {
    render(<RecipeCard productId="10" productUnit="cup" canEdit={false} />);

    expect(screen.getByText('Milk')).toBeInTheDocument();
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Remove Milk' })).not.toBeInTheDocument();
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument();
  });
});
