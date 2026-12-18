import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from 'sonner';
import QuickAddProductModal from './QuickAddProductModal';
import { initTestI18n } from '../testing/i18n';
import type { FullProduct, Product } from '../../features/products/useProducts';

const mocks = vi.hoisted(() => ({
  useProductFull: vi.fn(),
  createMutate: vi.fn(),
  updateMutate: vi.fn(),
  emptyAttributes: [] as unknown[],
  warehouses: [] as { id: string; name: string; isActive?: boolean }[],
  defaultWarehouseId: undefined as number | undefined,
  warehousesLoading: false,
}));

vi.mock('../../features/products/useProducts', () => ({
  useProductFull: mocks.useProductFull,
  useProductAttributes: () => ({ data: mocks.emptyAttributes }),
  useCreateProduct: () => ({ mutate: mocks.createMutate, isPending: false }),
  useUpdateProduct: () => ({ mutate: mocks.updateMutate, isPending: false }),
}));

vi.mock('../../features/categories/useCategories', () => ({
  useCategories: () => ({ data: [] }),
}));
vi.mock('../../features/suppliers/useSuppliers', () => ({
  useSuppliers: () => ({ data: { suppliers: [] } }),
}));
vi.mock('../../features/brands/useBrands', () => ({ useBrands: () => ({ data: [] }) }));
vi.mock('../../features/warehouses/useWarehouses', () => ({
  useWarehouses: () =>
    mocks.warehousesLoading
      ? { data: undefined, isLoading: true }
      : { data: mocks.warehouses, isLoading: false },
}));
vi.mock('../hooks/queries/useErpSettings', () => ({
  useErpSettings: () => ({ data: { defaultWarehouseId: mocks.defaultWarehouseId } }),
}));
vi.mock('@voxire/api', () => ({ uploadAsset: vi.fn() }));
vi.mock('@voxire/config', () => ({ cdnImageUrl: (url: string) => url }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

const listProduct: Product = {
  id: '1',
  name: 'List name',
  sku: 'SKU-1',
  salePrice: 5,
  stockQuantity: 3,
};

const fullProduct: FullProduct = {
  id: '1',
  name: 'Full name',
  sku: 'SKU-1',
  salePrice: 5,
  stockQuantity: 3,
  compareAtPrice: 7,
  taxRate: 10,
};

beforeAll(async () => {
  await initTestI18n('en');
});

describe('QuickAddProductModal edit seeding', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useProductFull.mockReset();
  });

  it('keeps in-progress input when the full product payload arrives late or refetches', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    const { rerender } = render(
      <QuickAddProductModal open onClose={vi.fn()} editing={listProduct} />
    );

    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Unsaved name' } });
    fireEvent.change(screen.getByLabelText('Sale price'), { target: { value: '9' } });

    mocks.useProductFull.mockReturnValue({ data: fullProduct });
    rerender(<QuickAddProductModal open onClose={vi.fn()} editing={listProduct} />);

    expect(screen.getByTestId('qap-name')).toHaveValue('Unsaved name');
    expect(screen.getByLabelText('Sale price')).toHaveValue(9);
  });

  it('seeds the PIM fields from the first full product payload while untouched', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    const { rerender } = render(
      <QuickAddProductModal open onClose={vi.fn()} editing={listProduct} />
    );
    expect(screen.getByTestId('qap-name')).toHaveValue('List name');

    mocks.useProductFull.mockReturnValue({ data: fullProduct });
    rerender(<QuickAddProductModal open onClose={vi.fn()} editing={listProduct} />);

    expect(screen.getByTestId('qap-name')).toHaveValue('Full name');
    expect(screen.getByLabelText('Compare-at price')).toHaveValue(7);
  });

  it('re-seeds when a different product is loaded for editing', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    const { rerender } = render(
      <QuickAddProductModal open onClose={vi.fn()} editing={listProduct} />
    );
    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Typed' } });

    rerender(
      <QuickAddProductModal
        open
        onClose={vi.fn()}
        editing={{ ...listProduct, id: '2', name: 'Second name' }}
      />
    );

    expect(screen.getByTestId('qap-name')).toHaveValue('Second name');
  });

  it('creates a product with only name and SKU without requiring optional fields', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    render(<QuickAddProductModal open onClose={vi.fn()} />);

    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Oat Milk' } });
    fireEvent.change(screen.getByTestId('qap-sku'), { target: { value: 'OAT-001' } });
    fireEvent.click(screen.getByTestId('qap-submit'));

    expect(toast.error).not.toHaveBeenCalled();
    expect(mocks.createMutate).toHaveBeenCalledWith(
      expect.objectContaining({
        name: 'Oat Milk',
        sku: 'OAT-001',
        categoryId: '0',
        supplierId: '0',
        barcode: '',
        description: '',
        unit: 'pcs',
      }),
      expect.any(Object)
    );
  });

  it('shows required fields error when name or SKU is missing', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    render(<QuickAddProductModal open onClose={vi.fn()} />);

    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Oat Milk' } });
    fireEvent.click(screen.getByTestId('qap-submit'));

    expect(toast.error).toHaveBeenCalledWith('Please fill required fields');
    expect(mocks.createMutate).not.toHaveBeenCalled();
  });
});

describe('QuickAddProductModal opening stock warehouse', () => {
  const twoWarehouses = [
    { id: '1', name: 'Main warehouse' },
    { id: '2', name: 'Back store' },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useProductFull.mockReturnValue({ data: undefined });
  });
  afterEach(() => {
    mocks.warehouses = [];
    mocks.defaultWarehouseId = undefined;
    mocks.warehousesLoading = false;
  });

  const fillRequired = (stock: string): void => {
    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Oat Milk' } });
    fireEvent.change(screen.getByTestId('qap-sku'), { target: { value: 'OAT-001' } });
    fireEvent.change(screen.getByLabelText('Stock'), { target: { value: stock } });
  };

  it('starts on the settings default and sends the chosen warehouse', () => {
    mocks.warehouses = twoWarehouses;
    mocks.defaultWarehouseId = 2;
    render(<QuickAddProductModal open onClose={vi.fn()} />);

    const select = screen.getByLabelText('Opening stock goes into');
    expect(select).toHaveValue('2');
    fillRequired('5');
    fireEvent.change(select, { target: { value: '1' } });
    fireEvent.click(screen.getByTestId('qap-submit'));

    expect(mocks.createMutate).toHaveBeenCalledWith(
      expect.objectContaining({ stockQuantity: 5, openingWarehouseId: '1' }),
      expect.any(Object)
    );
  });

  it('asks for a warehouse when there is opening stock and no usable default', () => {
    mocks.warehouses = twoWarehouses;
    mocks.defaultWarehouseId = 99;
    render(<QuickAddProductModal open onClose={vi.fn()} />);

    fillRequired('5');

    expect(screen.getByTestId('qap-submit')).toBeDisabled();
    expect(screen.getByText('Choose the warehouse for the opening stock')).toBeInTheDocument();
    fireEvent.click(screen.getByTestId('qap-submit'));
    expect(mocks.createMutate).not.toHaveBeenCalled();
  });

  it('sends no warehouse when there is no opening stock', () => {
    mocks.warehouses = twoWarehouses;
    mocks.defaultWarehouseId = 2;
    render(<QuickAddProductModal open onClose={vi.fn()} />);

    fillRequired('0');
    fireEvent.click(screen.getByTestId('qap-submit'));

    const [payload] = mocks.createMutate.mock.calls[0] ?? [];
    expect(payload).toBeDefined();
    expect(payload).not.toHaveProperty('openingWarehouseId', expect.anything());
  });

  it('waits for the warehouse list before creating with opening stock', () => {
    mocks.warehousesLoading = true;
    render(<QuickAddProductModal open onClose={vi.fn()} />);

    fillRequired('5');

    expect(screen.getByTestId('qap-submit')).toBeDisabled();
    fireEvent.click(screen.getByTestId('qap-submit'));
    expect(mocks.createMutate).not.toHaveBeenCalled();
  });

  it('hides the picker when editing or when the business has no warehouses', () => {
    const { unmount } = render(<QuickAddProductModal open onClose={vi.fn()} />);
    expect(screen.queryByLabelText('Opening stock goes into')).not.toBeInTheDocument();
    unmount();

    mocks.warehouses = twoWarehouses;
    render(<QuickAddProductModal open onClose={vi.fn()} editing={listProduct} />);
    expect(screen.queryByLabelText('Opening stock goes into')).not.toBeInTheDocument();
  });
});

describe('QuickAddProductModal supply flag', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useProductFull.mockReset();
  });

  it('creates a product as a supply when the box is ticked', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    render(<QuickAddProductModal open onClose={vi.fn()} />);
    const box = screen.getByRole('checkbox', { name: /Supply, not for sale/ });
    expect(box).not.toBeChecked();

    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Paper cups' } });
    fireEvent.change(screen.getByTestId('qap-sku'), { target: { value: 'CUP-12' } });
    fireEvent.click(box);
    fireEvent.click(screen.getByTestId('qap-submit'));

    expect(mocks.createMutate).toHaveBeenCalledWith(
      expect.objectContaining({ name: 'Paper cups', isSupply: true }),
      expect.any(Object)
    );
  });

  it('keeps a supply ticked when the full product has not loaded yet', () => {
    mocks.useProductFull.mockReturnValue({ data: undefined });
    render(
      <QuickAddProductModal open onClose={vi.fn()} editing={{ ...listProduct, isSupply: true }} />
    );
    expect(screen.getByRole('checkbox', { name: /Supply, not for sale/ })).toBeChecked();

    fireEvent.change(screen.getByTestId('qap-name'), { target: { value: 'Renamed' } });
    fireEvent.click(screen.getByTestId('qap-submit'));

    expect(mocks.updateMutate).toHaveBeenCalledWith(
      expect.objectContaining({ body: expect.objectContaining({ isSupply: true }) }),
      expect.any(Object)
    );
  });

  it('loads a supply ticked and sends false when it is unticked', () => {
    mocks.useProductFull.mockReturnValue({ data: { ...fullProduct, isSupply: true } });
    render(
      <QuickAddProductModal open onClose={vi.fn()} editing={{ ...listProduct, isSupply: true }} />
    );
    const box = screen.getByRole('checkbox', { name: /Supply, not for sale/ });
    expect(box).toBeChecked();
    expect(box).toHaveAccessibleDescription(/stays off the POS menu/);

    fireEvent.click(box);
    fireEvent.click(screen.getByTestId('qap-submit'));

    expect(mocks.updateMutate).toHaveBeenCalledWith(
      expect.objectContaining({ id: '1', body: expect.objectContaining({ isSupply: false }) }),
      expect.any(Object)
    );
  });
});
