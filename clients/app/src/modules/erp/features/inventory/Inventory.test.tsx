import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi, beforeAll } from 'vitest';
import userEvent from '@testing-library/user-event';
import Inventory from './Inventory';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  useProducts: vi.fn(),
  create: vi.fn(),
  canCreate: false,
  useStockLevels: vi.fn(),
}));

vi.mock('../../../../shared/stores/userStore', () => ({ useUserStore: () => null }));
vi.mock('../../shared/lib/erpPermissions', () => ({
  canErpPermission: (permission: string) => permission === 'erp:products:create' && mocks.canCreate,
}));

vi.mock('./useInventory', () => ({
  useStockLevels: mocks.useStockLevels,
}));

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  cdnImageUrl: () => undefined,
}));

vi.mock('@voxire/utils', () => ({
  useDebounce: (value: string) => value,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div>,
  },
}));

vi.mock('../products/useProducts', () => ({
  getProductStockStatus: () => 'In Stock',
  useProducts: mocks.useProducts,
  useCreateProduct: () => ({ mutateAsync: mocks.create }),
  productSkuExists: async () => false,
}));

vi.mock('../../shared/components/QuickAddProductModal', () => ({
  default: ({ open }: { open: boolean }) =>
    open ? <div data-testid="quick-add-modal-open" /> : null,
}));

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Inventory empty state', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.canCreate = false;
    mocks.useStockLevels.mockReturnValue({ data: new Map(), isError: false });
    mocks.useProducts.mockReturnValue({
      data: { products: [], total: 0, hasMore: false },
      isLoading: false,
    });
  });

  it('hides CSV import without product creation access', () => {
    render(<Inventory />);
    expect(screen.queryByRole('button', { name: 'Import CSV' })).not.toBeInTheDocument();
  });

  it('previews products and creates them only after confirmation', async () => {
    mocks.canCreate = true;
    const user = userEvent.setup();
    render(<Inventory />);
    await user.click(screen.getByRole('button', { name: 'Import CSV' }));
    const csv = 'name,sku,category_id,supplier_id,stock_quantity\nCoffee,CF,1,2,20\nTea,TE,1,2,5';
    await user.upload(
      screen.getByTestId('csv-file-input'),
      new File([csv], 'products.csv', { type: 'text/csv' })
    );
    const confirm = await screen.findByRole('button', { name: 'Import 2 rows' });
    expect(mocks.create).not.toHaveBeenCalled();
    await user.click(confirm);
    expect(mocks.create).toHaveBeenCalledTimes(2);
    expect(mocks.create).toHaveBeenLastCalledWith(
      expect.objectContaining({ sku: 'TE', stockQuantity: 5 })
    );
  });

  it('shows the illustration and clears the search on CTA click', () => {
    render(<Inventory />);

    const title = screen.getByText('No products found.');
    expect(title).toBeInTheDocument();

    const searchInput = screen.getByPlaceholderText('Search products…');
    fireEvent.change(searchInput, { target: { value: 'widget' } });
    expect(searchInput).toHaveValue('widget');

    const emptyState = title.parentElement as HTMLElement;
    fireEvent.click(within(emptyState).getByRole('button', { name: 'Clear Search' }));

    expect(searchInput).toHaveValue('');
  });

  it('does not show the empty state when products exist', () => {
    mocks.useProducts.mockReturnValue({
      data: {
        products: [{ id: 'p1', name: 'Widget', sku: 'W-1', stockQuantity: 5 }],
        total: 1,
        hasMore: false,
      },
      isLoading: false,
    });

    render(<Inventory />);

    expect(screen.queryByText('No products found.')).not.toBeInTheDocument();
  });
});

describe('Inventory stock by location', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useProducts.mockReturnValue({
      data: {
        products: [{ id: 'p1', name: 'Widget', sku: 'W-1', stockQuantity: 15 }],
        total: 1,
        hasMore: false,
      },
      isLoading: false,
    });
  });

  it('lists each warehouse and the stock not assigned to any warehouse', () => {
    mocks.useStockLevels.mockReturnValue({
      data: new Map([
        [
          'p1',
          [
            { productId: 'p1', locationKind: 'warehouse', locationName: 'Hamra Cafe', onHand: 10 },
            { productId: 'p1', locationKind: 'unassigned', locationName: 'Default', onHand: 5 },
          ],
        ],
      ]),
      isError: false,
    });

    render(<Inventory />);

    const breakdown = screen.getByRole('list', { name: 'Stock by location' });
    expect(within(breakdown).getByText('Hamra Cafe')).toBeInTheDocument();
    expect(within(breakdown).getByText('10')).toBeInTheDocument();
    expect(within(breakdown).getByText('Not assigned to a warehouse')).toBeInTheDocument();
    expect(within(breakdown).getByText('5')).toBeInTheDocument();
  });

  it('says so when stock per warehouse could not be loaded', () => {
    mocks.useStockLevels.mockReturnValue({ data: undefined, isError: true });

    render(<Inventory />);

    expect(screen.getByText('Could not load stock per warehouse')).toBeInTheDocument();
  });
});
