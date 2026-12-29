import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, it, expect, beforeEach, vi } from 'vitest';

vi.mock('@voxire/components', () => ({
  Spinner: () => <div data-testid="spinner" />,
  HelmetContainer: () => null,
}));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  cdnImageUrl: () => '',
}));

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
}));

const queryState = vi.hoisted(() => ({ isLoading: false }));
const updateItem = vi.hoisted(() => vi.fn());

vi.mock('../../shared/hooks/queries/useMenu', () => ({
  useGetMenu: () => queryState,
  useUpdateMenuItem: () => ({ mutate: updateItem, isPending: false }),
}));

vi.mock('../../shared/stores/userStore', () => {
  const state = { userId: 'u1', user: { effectiveAccess: undefined } };
  return {
    useUserStore: (select?: (value: typeof state) => unknown) => (select ? select(state) : state),
  };
});

const categoryState = vi.hoisted(() => ({
  data: [] as { id: string; name: string }[],
}));

vi.mock('../../modules/erp/features/categories/useCategories', () => {
  const mutation = { mutateAsync: vi.fn(), isPending: false };
  return {
    useCategories: () => ({
      data: categoryState.data,
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: vi.fn(),
    }),
    useCreateCategory: () => mutation,
    useUpdateCategory: () => mutation,
    useDeleteCategory: () => mutation,
    useReorderCategories: () => mutation,
  };
});

vi.mock('@tanstack/react-query', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

const menuState = vi.hoisted(() => ({
  items: [] as unknown[],
  status: 'success' as string,
  id: 'pos-menu',
  deleteCategory: vi.fn(),
  deleteBanner: vi.fn(),
  deleteMenuItem: vi.fn(),
}));

vi.mock('../../shared/stores/menuStore', () => ({
  useMenuStore: () => menuState,
}));

import Menu from './Menu';

beforeEach(() => {
  categoryState.data = [];
  menuState.items = [];
  menuState.status = 'success';
  queryState.isLoading = false;
});

describe('Menu item visibility', () => {
  // The price and the stock in the list are copies that go stale. Sent back,
  // they would undo a sale or somebody else's change.
  it.each([
    [true, 'Hide', false],
    [false, 'Activate', true],
  ])('sends only the availability (active: %s)', (isActive, label, next) => {
    updateItem.mockClear();
    menuState.items = [
      {
        _id: '42',
        itemId: '42',
        name: 'Kebab',
        type: 'item',
        details: { name: 'Kebab', price: 7, stock: 10, isActive },
      },
    ];
    render(<Menu />);
    fireEvent.click(screen.getByRole('button', { name: label }));

    expect(updateItem).toHaveBeenCalledTimes(1);
    expect(updateItem.mock.calls[0]![0]).toEqual({ id: '42', isActive: next });
  });
});

describe('Menu item pricing', () => {
  // pos_menu_items / erp products store sale_price as DECIMAL(10,2), the
  // contract declares float64, and useMenu's toStoreItems copies salePrice
  // straight into details.price. So details.price is major units and the
  // screen must not divide it.
  const item = (price: number) => ({
    _id: 'm1',
    itemId: 'm1',
    name: 'Kebab',
    type: 'item' as const,
    details: { name: 'Kebab', price, sku: 'K1', isActive: true },
  });

  it('renders the price as major units', () => {
    menuState.items = [item(12.5)];
    render(<Menu />);
    expect(screen.getByText('$12.50')).toBeInTheDocument();
  });

  it('does not divide the price by a hundred', () => {
    menuState.items = [item(1250)];
    render(<Menu />);
    expect(screen.getByText('$1,250.00')).toBeInTheDocument();
    expect(screen.queryByText('$12.50')).not.toBeInTheDocument();
  });

  it('renders a zero price as zero rather than blank', () => {
    menuState.items = [item(0)];
    render(<Menu />);
    expect(screen.getByText('$0.00')).toBeInTheDocument();
  });

  // renderItems, the nested path, is a second copy of the price markup. The
  // flat-item tests above do not reach it, which a mutation probe caught: the
  // /100 could be put back on this line with every test still passing.
  const category = (price: number) => ({
    _id: 'c1',
    itemId: 'c1',
    name: 'Grills',
    type: 'category' as const,
    menuItems: [],
    details: { name: 'Grills', menuItems: [item(price)] },
  });

  it('renders a nested item price as major units', () => {
    menuState.items = [category(12.5)];
    render(<Menu />);
    expect(screen.getByText('$12.50')).toBeInTheDocument();
  });

  it('does not divide a nested item price by a hundred', () => {
    menuState.items = [category(1250)];
    render(<Menu />);
    expect(screen.getByText('$1,250.00')).toBeInTheDocument();
    expect(screen.queryByText('$12.50')).not.toBeInTheDocument();
  });

  it('renders a fractional price without losing the cents', () => {
    menuState.items = [item(9.99)];
    render(<Menu />);
    expect(screen.getByText('$9.99')).toBeInTheDocument();
  });

  it('renders a spinner while menu query is loading', () => {
    queryState.isLoading = true;
    render(<Menu />);
    expect(screen.getByTestId('spinner')).toBeInTheDocument();
    expect(screen.queryByText('No POS menu items yet.')).not.toBeInTheDocument();
    queryState.isLoading = false;
  });
});

describe('Menu categories', () => {
  // The screen used to read only POS items, so the business's categories
  // (the ones the POS groups its items by) never appeared here.
  it('lists the business categories next to the items', () => {
    categoryState.data = [
      { id: '1', name: 'Coffee' },
      { id: '2', name: 'Pastry' },
    ];
    render(<Menu />);
    const list = screen.getByRole('list', { name: 'menu.categories.title' });
    expect(list).toHaveTextContent('Coffee');
    expect(list).toHaveTextContent('Pastry');
  });
});

describe('Items grouped by category', () => {
  const item = (id: string, name: string, categoryId?: string, category?: string) => ({
    _id: id,
    itemId: id,
    type: 'item',
    details: { name, price: 3, isActive: true, categoryId, category },
  });

  it('lists items under their category in category order, uncategorized last', () => {
    categoryState.data = [
      { id: '2', name: 'Pastry' },
      { id: '1', name: 'Coffee' },
    ];
    menuState.items = [
      item('11', 'Latte', '1', 'Coffee'),
      item('12', 'Water'),
      item('13', 'Croissant', '2', 'Pastry'),
      item('14', 'Flat white', '1', 'Coffee'),
    ];
    render(<Menu />);
    const groups = screen
      .getAllByRole('region', { name: /./ })
      .filter((region) => region.hasAttribute('data-category-group'));
    expect(
      groups.map((group) => [
        group.getAttribute('aria-label'),
        within(group)
          .getAllByRole('listitem')
          .map((row) => row.querySelector('p')?.textContent),
      ])
    ).toEqual([
      ['Pastry', ['Croissant']],
      ['Coffee', ['Latte', 'Flat white']],
      ['menu.items.uncategorized', ['Water']],
    ]);
  });

  it('keeps an item whose category is not listed yet under its own category name', () => {
    categoryState.data = [];
    menuState.items = [item('11', 'Latte', '1', 'Coffee')];
    render(<Menu />);
    expect(screen.getByRole('region', { name: 'Coffee' })).toHaveTextContent('Latte');
  });
});
