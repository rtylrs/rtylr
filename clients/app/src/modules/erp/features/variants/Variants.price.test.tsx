import React from 'react';
import path from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import i18n from 'i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import Variants from './Variants';

const mocks = vi.hoisted(() => ({ createVariant: vi.fn() }));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));
vi.mock('../products/useVariants', () => ({
  parseVariantAttributes: () => ({}),
  useVariants: () => ({ data: [], isLoading: false }),
  useCreateVariant: () => ({ mutateAsync: mocks.createVariant, isPending: false }),
}));
vi.mock('../products/useProducts', () => ({
  useProducts: () => ({
    data: { products: [{ id: '5201', name: 'Widget', sku: 'W-1' }], hasMore: false },
    isLoading: false,
    isError: false,
  }),
}));

describe.each(['en', 'ar', 'fr'])('the price of a new variant in %s', (language) => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.createVariant.mockResolvedValue({ variantId: '1' });
    await initTestI18nFrom(path.resolve(__dirname, '../../locales'), language, [
      path.resolve(__dirname, '../../../../locales'),
    ]);
    render(<Variants />);
    const [open] = screen.getAllByRole('button', { name: i18n.t('erp.variants.addVariant') });
    if (open) fireEvent.click(open);
    fireEvent.change(screen.getByRole('combobox', { name: i18n.t('erp.variants.selectProduct') }), {
      target: { value: '5201' },
    });
    fireEvent.change(screen.getByPlaceholderText(i18n.t('erp.variants.namePlaceholder')), {
      target: { value: 'Large' },
    });
  });

  const price = (): HTMLElement => screen.getByLabelText(i18n.t('erpCommon.price'));
  const create = (typed: string): void => {
    fireEvent.change(price(), { target: { value: typed } });
    fireEvent.click(screen.getByRole('button', { name: i18n.t('erpCommon.create') }));
  };

  it('reads a decimal comma', async () => {
    create('8,50');
    await waitFor(() =>
      expect(mocks.createVariant).toHaveBeenCalledWith(expect.objectContaining({ salePrice: 8.5 }))
    );
  });

  it('refuses a price it cannot read and keeps it as typed', () => {
    create('1.500');
    expect(mocks.createVariant).not.toHaveBeenCalled();
    expect(price()).toHaveFocus();
    expect(price()).toHaveValue('1.500');
    expect(price()).toHaveAccessibleDescription(i18n.t('common.typedNumber.twoDecimals'));
  });
});
