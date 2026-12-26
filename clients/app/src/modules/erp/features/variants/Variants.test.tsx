import React from 'react';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi, beforeAll } from 'vitest';
import Variants from './Variants';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  createVariant: vi.fn(),
  useVariants: vi.fn(),
}));

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div>,
  },
}));

vi.mock('../products/useVariants', () => ({
  parseVariantAttributes: () => ({}),
  useVariants: mocks.useVariants,
  useCreateVariant: () => ({ mutateAsync: mocks.createVariant, isPending: false }),
}));

// Two pages of one product each, filtered by the search as the server does it.
vi.mock('../products/useProducts', () => ({
  useProducts: ({ page, search }: { page: number; search: string }) => {
    const matches = [
      { id: '5201', name: 'Widget', sku: 'W-1' },
      { id: '5202', name: 'Gadget', sku: 'G-2' },
    ].filter((product) => product.name.toLowerCase().includes(search.toLowerCase()));
    return {
      data: { products: matches.slice(page - 1, page), hasMore: matches.length > page },
      isLoading: false,
      isError: false,
    };
  },
}));

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Variants empty state', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.createVariant.mockResolvedValue({ variantId: '1' });
    mocks.useVariants.mockReturnValue({ data: [], isLoading: false });
  });

  it('shows the illustration and empty copy, and opens the create form on CTA click', () => {
    render(<Variants />);

    const title = screen.getByText('No variants');
    expect(title).toBeInTheDocument();
    expect(screen.getByText('Add variants to differentiate your products')).toBeInTheDocument();

    const emptyState = title.parentElement as HTMLElement;
    fireEvent.click(within(emptyState).getByRole('button', { name: 'Add Variant' }));

    expect(screen.getByRole('combobox', { name: 'Select a product' })).toBeInTheDocument();
    expect(screen.getByRole('option', { name: 'Widget (W-1)' })).toBeInTheDocument();
  });

  it('creates the variant from a tenant-scoped product selection', async () => {
    render(<Variants />);
    fireEvent.click(screen.getByRole('button', { name: 'Add Variant' }));
    fireEvent.change(screen.getByRole('combobox', { name: 'Select a product' }), {
      target: { value: '5201' },
    });
    fireEvent.change(screen.getByPlaceholderText('Variant name (e.g. Large / Red)'), {
      target: { value: 'Large' },
    });
    fireEvent.change(screen.getByPlaceholderText('Price'), { target: { value: '12.5' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create' }));

    await waitFor(() =>
      expect(mocks.createVariant).toHaveBeenCalledWith(
        expect.objectContaining({ productId: '5201', name: 'Large', salePrice: 12.5 })
      )
    );
  });

  it.each([
    [
      'a search',
      () =>
        fireEvent.change(screen.getByRole('textbox', { name: 'Search products' }), {
          target: { value: 'gadget' },
        }),
    ],
    ['a page', () => fireEvent.click(screen.getByRole('button', { name: /next/i }))],
    [
      'a search with no match',
      () =>
        fireEvent.change(screen.getByRole('textbox', { name: 'Search products' }), {
          target: { value: 'nothing like it' },
        }),
    ],
  ])('keeps showing the chosen product after %s, and sends it', async (_how, change) => {
    render(<Variants />);
    fireEvent.click(screen.getByRole('button', { name: 'Add Variant' }));
    const picker = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Select a product' });
    fireEvent.change(picker, { target: { value: '5201' } });
    change();

    expect(picker.selectedOptions[0]?.textContent?.trim()).toBe('Widget (W-1)');
    expect(picker).toBeEnabled();

    fireEvent.change(screen.getByPlaceholderText('Variant name (e.g. Large / Red)'), {
      target: { value: 'Large' },
    });
    fireEvent.change(screen.getByPlaceholderText('Price'), { target: { value: '0' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create' }));
    await waitFor(() => expect(mocks.createVariant).toHaveBeenCalledTimes(1));
    expect(mocks.createVariant).toHaveBeenCalledWith(
      expect.objectContaining({ productId: '5201' })
    );
  });

  it('asks about a blank price, and sends 0 once the person chose it', async () => {
    render(<Variants />);
    fireEvent.click(screen.getByRole('button', { name: 'Add Variant' }));
    fireEvent.change(screen.getByRole('combobox', { name: 'Select a product' }), {
      target: { value: '5201' },
    });
    fireEvent.change(screen.getByPlaceholderText('Variant name (e.g. Large / Red)'), {
      target: { value: 'Large' },
    });
    const create = screen.getByRole('button', { name: 'Create' });
    const price = screen.getByRole('spinbutton', { name: 'Price' });
    fireEvent.click(create);
    fireEvent.click(create);

    expect(mocks.createVariant).not.toHaveBeenCalled();
    expect(price).toHaveFocus();
    expect(price).toBeInvalid();
    expect(price).toHaveAccessibleDescription('No price entered. Enter a price, or use 0.');
    // Focus reads the message with the field, so an alert would say it twice.
    expect(screen.queryByRole('alert')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Use 0 as the price' }));
    expect(price).toHaveValue(0);
    expect(price).not.toBeInvalid();
    expect(create).toHaveFocus();
    fireEvent.click(create);
    await waitFor(() => expect(mocks.createVariant).toHaveBeenCalledTimes(1));
    expect(mocks.createVariant).toHaveBeenCalledWith(expect.objectContaining({ salePrice: 0 }));
  });

  it('does not show the empty state when variants exist', () => {
    mocks.useVariants.mockReturnValue({
      data: [{ id: 'v1', name: 'Large', sku: 'V-1', stockQuantity: 5, salePrice: 10 }],
      isLoading: false,
    });

    render(<Variants />);

    expect(screen.queryByText('No variants')).not.toBeInTheDocument();
  });
});
