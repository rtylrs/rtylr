import path from 'node:path';
import { act, fireEvent, render, screen } from '@testing-library/react';
import i18n from 'i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import QuickAddProductModal from './QuickAddProductModal';
import type { FullProduct } from '../../features/products/useProducts';

const mocks = vi.hoisted(() => ({
  emptyAttributes: [] as unknown[],
  fullProduct: undefined as unknown,
  loadFailed: false,
  refetch: vi.fn(),
  createMutate: vi.fn(),
  updateMutate: vi.fn(),
}));

vi.mock('../../features/products/useProducts', () => ({
  useProductFull: () => ({
    data: mocks.fullProduct,
    isError: mocks.loadFailed,
    isFetching: false,
    refetch: mocks.refetch,
  }),
  useProductAttributes: () => ({ data: mocks.emptyAttributes }),
  useCreateProduct: () => ({ mutate: mocks.createMutate, isPending: false }),
  useUpdateProduct: () => ({ mutate: mocks.updateMutate, isPending: false }),
}));
vi.mock('../../features/categories/useCategories', () => ({ useCategories: () => ({ data: [] }) }));
vi.mock('../../features/suppliers/useSuppliers', () => ({
  useSuppliers: () => ({ data: { suppliers: [] } }),
}));
vi.mock('../../features/brands/useBrands', () => ({ useBrands: () => ({ data: [] }) }));
vi.mock('../../features/warehouses/useWarehouses', () => ({
  useWarehouses: () => ({ data: [], isLoading: false }),
}));
vi.mock('../hooks/queries/useErpSettings', () => ({ useErpSettings: () => ({ data: {} }) }));
vi.mock('@voxire/api', () => ({ uploadAsset: vi.fn() }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

const milk: FullProduct = {
  id: '1',
  name: 'Whole milk',
  sku: 'MLK-1',
  costPrice: 1.25,
  salePrice: 3.5,
  compareAtPrice: 4,
  taxRate: 11,
  stockQuantity: -2.5,
  weight: 1.03,
};

const field = (name: string): HTMLElement =>
  screen.getByLabelText(i18n.t(`erp.products.fields.${name}`));
const type = (name: string, value: string): void => {
  fireEvent.change(field(name), { target: { value } });
};
const save = (): void => {
  fireEvent.click(screen.getByTestId('qap-submit'));
};
const openNew = (): void => {
  render(<QuickAddProductModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Oat milk' } });
  fireEvent.change(screen.getByTestId('qap-sku'), { target: { value: 'OAT-1' } });
};
const openSaved = (product: FullProduct): void => {
  mocks.fullProduct = product;
  render(<QuickAddProductModal open onClose={vi.fn()} editing={product} />);
};

describe.each(['en', 'ar', 'fr'])('product numbers in %s', (language) => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.fullProduct = undefined;
    mocks.loadFailed = false;
    await initTestI18nFrom(path.resolve(__dirname, '../../locales'), language, [
      path.resolve(__dirname, '../../../../locales'),
    ]);
  });

  const sent = (call: number) => mocks.updateMutate.mock.calls[call]?.[0].body;

  it('saves what was typed with a decimal comma', () => {
    openNew();
    type('costPrice', '5,25');
    type('salePrice', '8,50');
    type('compareAt', '9,90');
    type('taxRate', '7,5');
    type('stock', '2,5');
    type('lowStock', '1,5');
    type('reorderPoint', '4,5');
    type('weight', '0,75');
    type('length', '10,5');
    type('width', '20,5');
    type('height', '30,5');
    type('leadTime', '3');
    save();
    expect(mocks.createMutate.mock.calls[0]?.[0]).toMatchObject({
      costPrice: 5.25,
      salePrice: 8.5,
      compareAtPrice: 9.9,
      taxRate: 7.5,
      stockQuantity: 2.5,
      lowStockThreshold: 1.5,
      reorderQuantity: 4.5,
      weight: 0.75,
      length: 10.5,
      width: 20.5,
      height: 30.5,
      leadTimeDays: 3,
    });
  });

  it('leaves out what was not filled in, so nothing is saved as 0', () => {
    openNew();
    save();
    const [sent] = mocks.createMutate.mock.calls[0] ?? [];
    expect(sent).toMatchObject({ name: 'Oat milk', sku: 'OAT-1' });
    for (const key of ['costPrice', 'salePrice', 'taxRate', 'stockQuantity', 'weight', 'height'])
      expect(sent[key]).toBeUndefined();
  });

  it('saves a typed 0', () => {
    openNew();
    type('costPrice', '0');
    type('salePrice', '0');
    save();
    expect(mocks.createMutate.mock.calls[0]?.[0]).toMatchObject({ costPrice: 0, salePrice: 0 });
  });

  it.each(['costPrice', 'salePrice', 'compareAt', 'taxRate', 'stock', 'weight', 'height'])(
    'refuses a %s it cannot read, keeps it as typed and saves nothing',
    (name) => {
      openNew();
      type('costPrice', '1');
      type('salePrice', '2');
      type(name, '12,34,5');
      save();
      expect(mocks.createMutate).not.toHaveBeenCalled();
      expect(field(name)).toHaveFocus();
      expect(field(name)).toBeInvalid();
      expect(field(name)).toHaveValue('12,34,5');

      type(name, '3');
      expect(field(name)).not.toBeInvalid();
      save();
      expect(mocks.createMutate).toHaveBeenCalledTimes(1);
    }
  );

  it('does not turn a saved number into 0 when its field is emptied', () => {
    openSaved(milk);
    for (const name of ['salePrice', 'compareAt', 'taxRate', 'stock', 'weight']) type(name, '');
    save();
    expect(mocks.updateMutate).not.toHaveBeenCalled();
    for (const name of ['salePrice', 'compareAt', 'taxRate', 'stock', 'weight'])
      expect(field(name)).toHaveAccessibleDescription(i18n.t('common.typedNumber.empty'));
  });

  it('saves an untouched product as it was, without its negative stock', () => {
    openSaved(milk);
    save();
    expect(mocks.updateMutate.mock.calls[0]?.[0].body).toMatchObject({
      costPrice: 1.25,
      salePrice: 3.5,
      compareAtPrice: 4,
      taxRate: 11,
      weight: 1.03,
    });
    expect(sent(0).stockQuantity).toBeUndefined();
  });

  it('does not send the stock with another change, so a sale made meanwhile stays', () => {
    openSaved({ ...milk, stockQuantity: 10 });
    type('salePrice', '4');
    // Two were sold while the form was open, and the product was read again.
    mocks.fullProduct = { ...milk, stockQuantity: 8 };
    type('salePrice', '4.5');
    save();
    expect(sent(0)).toMatchObject({ salePrice: 4.5 });
    expect(sent(0).stockQuantity).toBeUndefined();
  });

  it('sends a stock that was changed, also down to 0', () => {
    openSaved({ ...milk, stockQuantity: 10 });
    type('stock', '7.5');
    save();
    expect(sent(0).stockQuantity).toBe(7.5);
    type('stock', '0');
    save();
    expect(sent(1).stockQuantity).toBe(0);
  });

  it('sends a changed stock again when the save failed', () => {
    openSaved({ ...milk, stockQuantity: 10 });
    type('stock', '12');
    save();
    act(() => mocks.updateMutate.mock.calls[0]?.[1].onError());
    save();
    expect(sent(1).stockQuantity).toBe(12);
  });

  it('sends a changed stock once, not again with the next edit', () => {
    openSaved({ ...milk, stockQuantity: 10 });
    type('stock', '12');
    save();
    act(() => mocks.updateMutate.mock.calls[0]?.[1].onSuccess());
    type('salePrice', '4.5');
    save();
    expect(sent(1)).toMatchObject({ salePrice: 4.5 });
    expect(sent(1).stockQuantity).toBeUndefined();
  });

  const row = { id: '1', name: 'Whole milk', sku: 'MLK-1', costPrice: 1.25, salePrice: 3.5 };

  it('locks an edit until the full product is there, then fills it in', () => {
    const { rerender } = render(<QuickAddProductModal open onClose={vi.fn()} editing={row} />);
    expect(screen.getByRole('status')).toHaveTextContent(i18n.t('erpCommon.loading'));
    expect(screen.getByTestId('qap-name')).toBeDisabled();
    expect(field('salePrice')).toBeDisabled();
    expect(screen.getByTestId('qap-submit')).toBeDisabled();
    save();
    expect(mocks.updateMutate).not.toHaveBeenCalled();

    // The full product of another row must not unlock this one.
    mocks.fullProduct = { ...milk, id: '2' };
    rerender(<QuickAddProductModal open onClose={vi.fn()} editing={{ ...row }} />);
    expect(screen.getByTestId('qap-submit')).toBeDisabled();

    mocks.fullProduct = milk;
    rerender(<QuickAddProductModal open onClose={vi.fn()} editing={{ ...row }} />);
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.getByTestId('qap-name')).toBeEnabled();
    expect(screen.getByTestId('qap-name')).toHaveFocus();
    expect(field('compareAt')).toHaveValue('4');
    save();
    expect(mocks.updateMutate.mock.calls[0]?.[0].body).toMatchObject({
      compareAtPrice: 4,
      taxRate: 11,
    });
  });

  it('says that the product did not load and tries again', () => {
    mocks.loadFailed = true;
    render(<QuickAddProductModal open onClose={vi.fn()} editing={row} />);
    expect(screen.getByRole('alert')).toHaveTextContent(i18n.t('erp.products.editLoadFailed'));
    expect(screen.getByTestId('qap-submit')).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: i18n.t('erp.products.retry') }));
    expect(mocks.refetch).toHaveBeenCalledTimes(1);
  });

  it('does not lock a new product', () => {
    openNew();
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.getByTestId('qap-submit')).toBeEnabled();
  });
});
