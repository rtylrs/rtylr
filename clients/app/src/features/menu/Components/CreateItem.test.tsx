import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { validateUpdateMenuItemRequest } from '@voxire/voxie/pos/menu_item/v1/types';
import common from '../../../locales/en/common.json';
import menu from '../../../locales/en/menu.json';

const i18n = createInstance();
void i18n.init({
  lng: 'en',
  resources: { en: { translation: { common, menu } } },
  interpolation: { escapeValue: false },
});

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const routeState = vi.hoisted(() => ({
  search: {} as Record<string, unknown>,
  searchStr: '?itemId=42',
}));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  useRouterState: ({ select }: { select: (s: unknown) => unknown }) =>
    select({ location: { search: routeState.search, searchStr: routeState.searchStr } }),
}));

const mutations = vi.hoisted(() => ({
  create: vi.fn(),
  update: vi.fn(),
}));
vi.mock('../../../shared/hooks/queries/useMenu', () => ({
  useGetMenu: () => ({}),
  useCreateMenuItem: () => ({ mutateAsync: mutations.create, isPending: false }),
  useUpdateMenuItem: () => ({ mutateAsync: mutations.update, isPending: false }),
}));

const categoryList = vi.hoisted(() => ({
  state: {} as { data?: { id: string; name: string }[]; isLoading?: boolean; isError?: boolean },
}));
vi.mock('../../../modules/erp/features/categories/useCategories', () => ({
  useCategories: () => categoryList.state,
}));

vi.mock('../../../shared/stores/userStore', () => ({
  useUserStore: () => ({ user: { id: 'u1' } }),
}));

vi.mock('../../../shared/stores/menuStore', () => ({
  useMenuStore: () => ({
    items: [
      {
        _id: '42',
        itemId: '42',
        type: 'item',
        details: {
          name: 'Flat white',
          price: 4,
          stock: 3,
          isActive: true,
          categoryId: '1',
          category: 'Coffee',
        },
      },
    ],
  }),
}));

const menuApi = vi.hoisted(() => ({
  listBranchMenuItems: vi.fn(),
  upsertBranchMenuItem: vi.fn(),
}));
vi.mock('../../../shared/lib/clients', () => ({
  menuClient: menuApi,
  businessClient: {},
  posLocationClient: {},
  tableClient: {},
}));

const toastError = vi.hoisted(() => vi.fn());
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: toastError } }));

import CreateItem from './CreateItem';

const storedDefault = {
  id: '9',
  menuItemId: '42',
  isVisible: false,
  hasPriceOverride: true,
  priceOverride: 5,
  displayOrder: 3,
  featuredBadge: 'New',
  dietaryTags: ['vegan'],
  allergens: ['milk'],
  calories: 120,
  mediaUrls: ['https://cdn.example/a.jpg'],
  upsellItemIds: ['7'],
  prepMinutes: 8,
};

function renderForm() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <CreateItem />
      </QueryClientProvider>
    </I18nextProvider>
  );
}

async function prepInput(expected: string) {
  const input = await screen.findByLabelText('Prep time (min)');
  await waitFor(() => expect(input).toHaveValue(expected === '' ? null : Number(expected)));
  await waitFor(() => expect(input).not.toBeDisabled());
  return input;
}

// Submit the form directly so the component's own validation is what runs.
function save() {
  const form = screen.getByRole('button', { name: 'Save item' }).closest('form');
  if (!form) throw new Error('form not found');
  fireEvent.submit(form);
}

beforeEach(() => {
  vi.clearAllMocks();
  routeState.search = {};
  routeState.searchStr = '?itemId=42';
  menuApi.listBranchMenuItems.mockResolvedValue({ items: [storedDefault] });
  menuApi.upsertBranchMenuItem.mockImplementation(async (req: unknown) => ({ item: req }));
  mutations.update.mockResolvedValue({});
  mutations.create.mockResolvedValue({ itemId: '77' });
  categoryList.state = {
    data: [
      { id: '1', name: 'Coffee' },
      { id: '2', name: 'Pastry' },
    ],
  };
});

describe('CreateItem prep time', () => {
  it('saves a changed prep time on the default row and keeps its other fields', async () => {
    renderForm();
    fireEvent.change(await prepInput('8'), { target: { value: '15' } });
    save();

    await waitFor(() => expect(menuApi.upsertBranchMenuItem).toHaveBeenCalledTimes(1));
    expect(mutations.update).toHaveBeenCalledTimes(1);
    expect(menuApi.upsertBranchMenuItem).toHaveBeenCalledWith({
      menuItemId: '42',
      isVisible: false,
      hasPriceOverride: true,
      priceOverride: 5,
      displayOrder: 3,
      featuredBadge: 'New',
      dietaryTags: ['vegan'],
      allergens: ['milk'],
      calories: 120,
      mediaUrls: ['https://cdn.example/a.jpg'],
      upsellItemIds: ['7'],
      prepMinutes: 15,
    });
  });

  it('clears the prep time when the field is emptied', async () => {
    renderForm();
    fireEvent.change(await prepInput('8'), { target: { value: '' } });
    save();

    await waitFor(() => expect(menuApi.upsertBranchMenuItem).toHaveBeenCalledTimes(1));
    expect(menuApi.upsertBranchMenuItem.mock.calls[0][0]).not.toHaveProperty('prepMinutes');
  });

  it('does not write the menu row when the prep time is untouched', async () => {
    renderForm();
    await prepInput('8');
    save();

    await waitFor(() => expect(mutations.update).toHaveBeenCalledTimes(1));
    expect(menuApi.upsertBranchMenuItem).not.toHaveBeenCalled();
  });

  it('rejects an out-of-range prep time before saving anything', async () => {
    renderForm();
    fireEvent.change(await prepInput('8'), { target: { value: '121' } });
    save();

    await waitFor(() => expect(toastError).toHaveBeenCalledTimes(1));
    expect(mutations.update).not.toHaveBeenCalled();
    expect(menuApi.upsertBranchMenuItem).not.toHaveBeenCalled();
  });

  it('sets the prep time on a newly created item', async () => {
    routeState.search = {};
    routeState.searchStr = '';
    renderForm();
    fireEvent.change(screen.getByLabelText('Name *'), { target: { value: 'Mocha' } });
    fireEvent.change(screen.getByLabelText('Price *'), { target: { value: '4.5' } });
    fireEvent.change(await prepInput(''), { target: { value: '0' } });
    save();

    await waitFor(() => expect(menuApi.upsertBranchMenuItem).toHaveBeenCalledTimes(1));
    expect(menuApi.listBranchMenuItems).not.toHaveBeenCalled();
    expect(menuApi.upsertBranchMenuItem.mock.calls[0][0]).toMatchObject({
      menuItemId: '77',
      isVisible: true,
      hasPriceOverride: false,
      prepMinutes: 0,
    });
  });
});

describe('CreateItem edit URL itemId decoding (T-1006)', () => {
  it('prefills and saves with an unquoted int64 id when router JSON-quotes itemId in searchStr', async () => {
    routeState.search = { itemId: '42' };
    routeState.searchStr = '?itemId=%2242%22';
    renderForm();

    await waitFor(() => expect(screen.getByLabelText('Name *')).toHaveValue('Flat white'));
    expect(screen.getByLabelText('Price *')).toHaveValue(4);

    fireEvent.change(screen.getByLabelText('Name *'), { target: { value: 'كابتشينو' } });
    save();

    await waitFor(() => expect(mutations.update).toHaveBeenCalledTimes(1));
    const payload = mutations.update.mock.calls[0][0] as {
      id: string;
      name: string;
      salePrice: number;
      isActive: boolean;
      stock: number;
      description?: string;
    };
    expect(payload.id).toBe('42');
    expect(payload.name).toBe('كابتشينو');
    expect(
      validateUpdateMenuItemRequest({
        id: payload.id,
        body: {
          name: payload.name,
          salePrice: payload.salePrice,
          isActive: payload.isActive,
          stock: payload.stock,
          description: payload.description,
        },
      })
    ).toEqual([]);
  });

  it('strips JSON quotes even when only raw searchStr is populated', async () => {
    routeState.search = {};
    routeState.searchStr = '?itemId=%2242%22';
    renderForm();

    await waitFor(() => expect(screen.getByLabelText('Name *')).toHaveValue('Flat white'));
    save();

    await waitFor(() => expect(mutations.update).toHaveBeenCalledTimes(1));
    expect((mutations.update.mock.calls[0][0] as { id: string }).id).toBe('42');
  });

  it('normalizes a numeric itemId parsed from an unquoted URL', async () => {
    routeState.search = { itemId: 42 };
    routeState.searchStr = '?itemId=42';
    renderForm();

    await waitFor(() => expect(screen.getByLabelText('Name *')).toHaveValue('Flat white'));
    save();

    await waitFor(() => expect(mutations.update).toHaveBeenCalledTimes(1));
    expect((mutations.update.mock.calls[0][0] as { id: string }).id).toBe('42');
  });
});

describe('CreateItem sends only what was changed', () => {
  async function openItem() {
    renderForm();
    await waitFor(() => expect(screen.getByLabelText('Name *')).toHaveValue('Flat white'));
  }
  async function sent() {
    await waitFor(() => expect(mutations.update).toHaveBeenCalledTimes(1));
    return mutations.update.mock.calls[0]![0];
  }
  const type = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(label), { target: { value } });

  it('sends a new price without the stock it loaded', async () => {
    await openItem();
    type('Price *', '5');
    save();
    expect(await sent()).toEqual({ id: '42', salePrice: 5 });
  });

  it('sends a typed stock, zero included, without the price', async () => {
    await openItem();
    type('Stock', '0');
    save();
    expect(await sent()).toEqual({ id: '42', stock: 0 });
  });

  it('sends a new name and description alone', async () => {
    await openItem();
    type('Name *', 'Cortado');
    type('Description (optional)', 'Small and strong');
    save();
    expect(await sent()).toEqual({
      id: '42',
      name: 'Cortado',
      description: 'Small and strong',
    });
  });

  it.each([
    ['Stock', '', 'Enter a valid stock count of 0 or more'],
    ['Stock', '-2', 'Enter a valid stock count of 0 or more'],
    ['Price *', '', 'Please enter a valid non-negative price'],
  ])('refuses %s "%s" instead of saving 0', async (label, value, message) => {
    await openItem();
    type(label, value);
    save();
    await waitFor(() => expect(toastError).toHaveBeenCalledWith(message));
    expect(mutations.update).not.toHaveBeenCalled();
  });

  it('creates a new item, which has a SKU and no stock field', async () => {
    routeState.searchStr = '';
    renderForm();
    expect(screen.queryByLabelText('Stock')).not.toBeInTheDocument();
    type('Name *', 'Mocha');
    type('Price *', '4.5');
    type('SKU (optional)', 'MOC-1');
    save();
    await waitFor(() => expect(mutations.create).toHaveBeenCalledTimes(1));
    expect(mutations.create.mock.calls[0]![0]).toEqual({
      name: 'Mocha',
      sku: 'MOC-1',
      salePrice: 4.5,
    });
  });
});

describe('CreateItem category', () => {
  const category = () => screen.getByLabelText('Category');

  it('shows the item category and saves a changed one', async () => {
    renderForm();
    await waitFor(() => expect(category()).toHaveValue('1'));
    fireEvent.change(category(), { target: { value: '2' } });
    save();
    await waitFor(() =>
      expect(mutations.update).toHaveBeenCalledWith(expect.objectContaining({ categoryId: '2' }))
    );
  });

  it('keeps the category when it was not touched', async () => {
    renderForm();
    await waitFor(() => expect(category()).toHaveValue('1'));
    save();
    await waitFor(() => expect(mutations.update).toHaveBeenCalled());
    expect(mutations.update.mock.calls[0][0]).not.toHaveProperty('categoryId');
  });

  it('clears the category with No category', async () => {
    renderForm();
    await waitFor(() => expect(category()).toHaveValue('1'));
    fireEvent.change(category(), { target: { value: '' } });
    save();
    await waitFor(() =>
      expect(mutations.update).toHaveBeenCalledWith(expect.objectContaining({ categoryId: '0' }))
    );
  });

  it('creates a new item in the chosen category', async () => {
    routeState.searchStr = '';
    renderForm();
    fireEvent.change(screen.getByLabelText('Name *'), { target: { value: 'Muffin' } });
    fireEvent.change(screen.getByLabelText('Price *'), { target: { value: '3' } });
    fireEvent.change(category(), { target: { value: '2' } });
    save();
    await waitFor(() =>
      expect(mutations.create).toHaveBeenCalledWith(expect.objectContaining({ categoryId: '2' }))
    );
  });
});

describe('CreateItem category list not loaded', () => {
  it('keeps showing the saved category and says the list failed', async () => {
    categoryList.state = { isError: true };
    renderForm();
    const select = screen.getByLabelText('Category');
    await waitFor(() => expect(select).toHaveValue('1'));
    expect(within(select).getByRole('option', { name: 'Coffee' })).toBeInTheDocument();
    expect(
      screen.getByText(
        'Categories could not load. The item keeps its category unless you change it.'
      )
    ).toBeInTheDocument();
    save();
    await waitFor(() => expect(mutations.update).toHaveBeenCalled());
    expect(mutations.update.mock.calls[0][0]).not.toHaveProperty('categoryId');
  });

  it('cannot be changed while the list loads', async () => {
    categoryList.state = { isLoading: true };
    renderForm();
    const select = screen.getByLabelText('Category');
    await waitFor(() => expect(select).toHaveValue('1'));
    expect(select).toBeDisabled();
  });
});
