import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import common from '../../../locales/en/common.json';
import menu from '../../../locales/en/menu.json';

const i18n = createInstance();
void i18n.init({
  lng: 'en',
  resources: { en: { translation: { common, menu } } },
  interpolation: { escapeValue: false },
});

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const routeState = vi.hoisted(() => ({ searchStr: '?itemId=42' }));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  useRouterState: ({ select }: { select: (s: unknown) => unknown }) =>
    select({ location: { searchStr: routeState.searchStr } }),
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
        details: { name: 'Flat white', price: 4, stock: 3, isActive: true },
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
  routeState.searchStr = '?itemId=42';
  menuApi.listBranchMenuItems.mockResolvedValue({ items: [storedDefault] });
  menuApi.upsertBranchMenuItem.mockImplementation(async (req: unknown) => ({ item: req }));
  mutations.update.mockResolvedValue({});
  mutations.create.mockResolvedValue({ itemId: '77' });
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
