import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/erp/category/v1/client';
import type { EffectiveAccess } from '@voxire/types';
import enCommon from '../../../locales/en/common.json';
import enMenu from '../../../locales/en/menu.json';
import arCommon from '../../../locales/ar/common.json';
import arMenu from '../../../locales/ar/menu.json';
import frCommon from '../../../locales/fr/common.json';
import frMenu from '../../../locales/fr/menu.json';

const api = vi.hoisted(() => ({
  listCategories: vi.fn(),
  createCategory: vi.fn(),
  updateCategory: vi.fn(),
  deleteCategory: vi.fn(),
  reorderCategories: vi.fn(),
}));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  createOneKitClient: () => api,
}));

const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock('sonner', () => ({ toast: toasts }));

const session = vi.hoisted(() => ({ access: null as EffectiveAccess | null }));
vi.mock('../../../shared/stores/userStore', () => ({
  useUserStore: (
    select: (state: { user: { effectiveAccess: EffectiveAccess | null } }) => unknown
  ) => select({ user: { effectiveAccess: session.access } }),
}));

import MenuCategories from './MenuCategories';

function access(kind: 'owner' | 'admin' | 'editor' | 'viewer'): EffectiveAccess {
  const permissions =
    kind === 'editor' ? ['menu:menus:view', 'menu:menus:edit'] : ['menu:menus:view'];
  return {
    businessId: '71',
    isOwner: kind === 'owner',
    isAdmin: kind === 'admin',
    dashPermissions: [],
    subscribedApps: ['menu'],
    licenses: [],
    authorizationVersion: 1,
    apps: [
      {
        appId: 'menu',
        licensed: true,
        hasAccess: true,
        permissions,
        permissionScopes: {},
        sources: ['explicit'],
      },
    ],
  };
}

const coffee = { id: '1', ownerId: '71', name: 'Coffee', description: '' };
const pastry = { id: '2', ownerId: '71', name: 'Pastry', description: 'Baked daily' };

function page(categories: unknown[]) {
  return { categories, total: categories.length, hasMore: false, limit: 100, offset: 0 };
}

function renderCategories(lng: 'en' | 'ar' | 'fr' = 'en') {
  const i18n = createInstance();
  void i18n.init({
    lng,
    resources: {
      en: { translation: { common: enCommon, menu: enMenu } },
      ar: { translation: { common: arCommon, menu: arMenu } },
      fr: { translation: { common: frCommon, menu: frMenu } },
    },
    interpolation: { escapeValue: false },
  });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <MenuCategories />
      </QueryClientProvider>
    </I18nextProvider>
  );
}

const nameField = () => screen.getByLabelText('Category name');
const addButton = () => screen.getByRole('button', { name: 'Add category' });

beforeEach(() => {
  vi.clearAllMocks();
  session.access = access('editor');
  api.listCategories.mockResolvedValue(page([coffee, pastry]));
  api.createCategory.mockResolvedValue({ categoryId: '3', message: 'ok' });
  api.updateCategory.mockResolvedValue({ message: 'ok' });
  api.deleteCategory.mockResolvedValue({ message: 'ok' });
  api.reorderCategories.mockResolvedValue({ message: 'ok' });
});

describe('Menu categories list', () => {
  it('lists the business categories from the catalogue', async () => {
    renderCategories();
    const list = await screen.findByRole('list', { name: 'Categories' });
    expect(
      within(list)
        .getAllByRole('listitem')
        .map((row) => row.textContent)
    ).toEqual([expect.stringContaining('Coffee'), expect.stringContaining('Pastry')]);
    expect(api.listCategories).toHaveBeenCalledWith({ limit: expect.any(Number), offset: 0 });
  });

  it('offers an Add category action in the empty state that focuses the name field', async () => {
    api.listCategories.mockResolvedValue(page([]));
    renderCategories();
    const empty = await screen.findByText('No categories yet');
    const emptyState = empty.closest('[data-empty-state]') as HTMLElement;
    fireEvent.click(within(emptyState).getByRole('button', { name: 'Add category' }));
    expect(nameField()).toHaveFocus();
  });

  it('shows a translated error with a retry when the list cannot load', async () => {
    api.listCategories.mockRejectedValueOnce(new ApiError(500, JSON.stringify({ message: 'x' })));
    renderCategories();
    expect(await screen.findByText('Could not load categories.')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Coffee')).toBeInTheDocument();
  });

  it.each(['owner', 'admin'] as const)('lets an %s manage categories', async (kind) => {
    session.access = access(kind);
    renderCategories();
    expect(await screen.findByRole('button', { name: 'Rename Coffee' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Delete Coffee' })).toBeInTheDocument();
    expect(addButton()).toBeInTheDocument();
  });

  it('shows the list without controls to a member who can only view the menu', async () => {
    session.access = access('viewer');
    renderCategories();
    expect(await screen.findByText('Coffee')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Add category' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Rename Coffee' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Delete Coffee' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Move Coffee down' })).not.toBeInTheDocument();
    expect(
      screen.getByText('Only people who can edit the menu can change categories.')
    ).toBeInTheDocument();
  });
});

describe('Adding a category', () => {
  it('creates the trimmed name and refreshes the list', async () => {
    renderCategories();
    await screen.findByText('Coffee');
    api.listCategories.mockResolvedValue(
      page([coffee, pastry, { id: '3', ownerId: '71', name: '[test] Hot drinks' }])
    );
    fireEvent.change(nameField(), { target: { value: '  [test] Hot drinks ' } });
    fireEvent.click(addButton());

    await waitFor(() =>
      expect(api.createCategory).toHaveBeenCalledWith({
        name: '[test] Hot drinks',
        description: '',
      })
    );
    expect(await screen.findByText('[test] Hot drinks')).toBeInTheDocument();
    expect(nameField()).toHaveValue('');
    expect(toasts.success).toHaveBeenCalledWith('Category [test] Hot drinks added');
  });

  it.each([
    ['   ', 'Enter a category name.'],
    ['x'.repeat(256), 'Use 255 characters or fewer.'],
    [' coffee ', 'A category with this name already exists.'],
  ])('refuses %j before calling the server', async (name, message) => {
    renderCategories();
    await screen.findByText('Coffee');
    fireEvent.change(nameField(), { target: { value: name } });
    fireEvent.click(addButton());
    expect(await screen.findByRole('alert')).toHaveTextContent(message);
    expect(nameField()).toHaveAttribute('aria-invalid', 'true');
    expect(api.createCategory).not.toHaveBeenCalled();
  });

  it('shows the server refusal of a taken name in the user language', async () => {
    api.createCategory.mockRejectedValueOnce(
      new ApiError(409, JSON.stringify({ message: 'taken', code: 'category_name_taken' }))
    );
    renderCategories('fr');
    await screen.findByText('Coffee');
    fireEvent.change(screen.getByLabelText('Nom de la catégorie'), {
      target: { value: 'Café' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Ajouter une catégorie' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Une catégorie porte déjà ce nom.');
  });

  it('shows a refusal for a missing permission in Arabic', async () => {
    api.createCategory.mockRejectedValueOnce(
      new ApiError(403, JSON.stringify({ message: 'denied' }))
    );
    renderCategories('ar');
    await screen.findByText('Coffee');
    fireEvent.change(screen.getByLabelText('اسم الفئة'), { target: { value: 'مشروبات' } });
    fireEvent.click(screen.getByRole('button', { name: 'إضافة فئة' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('ليست لديك صلاحية لتغيير الفئات.');
  });
});

describe('Renaming and deleting a category', () => {
  it('renames a category in place', async () => {
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Rename Pastry' }));
    const field = screen.getByLabelText('New name for Pastry');
    expect(field).toHaveValue('Pastry');
    fireEvent.change(field, { target: { value: 'Bakery' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() =>
      expect(api.updateCategory).toHaveBeenCalledWith({
        id: '2',
        body: { name: 'Bakery', description: 'Baked daily' },
      })
    );
    await waitFor(() =>
      expect(screen.queryByLabelText('New name for Pastry')).not.toBeInTheDocument()
    );
    expect(toasts.success).toHaveBeenCalledWith('Category renamed');
  });

  it('checks a new name and keeps the editor open on a refusal', async () => {
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Rename Pastry' }));
    const field = screen.getByLabelText('New name for Pastry');
    fireEvent.change(field, { target: { value: 'COFFEE' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'A category with this name already exists.'
    );
    expect(api.updateCategory).not.toHaveBeenCalled();

    api.updateCategory.mockRejectedValueOnce(
      new ApiError(404, JSON.stringify({ message: 'gone', code: 'category_not_found' }))
    );
    fireEvent.change(field, { target: { value: 'Bakery' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'This category no longer exists. The list has been refreshed.'
    );
  });

  it('deletes a category after confirmation', async () => {
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Delete Pastry' }));
    const dialog = await screen.findByRole('dialog');
    expect(dialog).toHaveTextContent('Delete Pastry?');
    expect(dialog).toHaveTextContent('Its items are kept and become uncategorized');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(api.deleteCategory).toHaveBeenCalledWith({ id: '2' }));
    expect(toasts.success).toHaveBeenCalledWith('Category deleted');
  });
});

describe('Screens that show category names', () => {
  // The menu and the product lists show each item's category, so a rename or a
  // delete must refresh them as well as the category list.
  const refreshedKeys = (spy: {
    mock: { calls: [filters?: { queryKey?: unknown }, ...rest: unknown[]][] };
  }) => spy.mock.calls.map(([filters]) => filters?.queryKey);
  const menuAndProductKeys = [['menus'], ['menu'], ['products'], ['product'], ['product-full']];

  it('refreshes the menu and products after a rename', async () => {
    const invalidate = vi.spyOn(QueryClient.prototype, 'invalidateQueries');
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Rename Pastry' }));
    fireEvent.change(screen.getByLabelText('New name for Pastry'), {
      target: { value: 'Bakery' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toasts.success).toHaveBeenCalledWith('Category renamed'));
    expect(refreshedKeys(invalidate)).toEqual(expect.arrayContaining(menuAndProductKeys));
    invalidate.mockRestore();
  });

  it('refreshes the menu and products after a delete', async () => {
    const invalidate = vi.spyOn(QueryClient.prototype, 'invalidateQueries');
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Delete Pastry' }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Delete' }));

    await waitFor(() => expect(toasts.success).toHaveBeenCalledWith('Category deleted'));
    expect(refreshedKeys(invalidate)).toEqual(expect.arrayContaining(menuAndProductKeys));
    invalidate.mockRestore();
  });
});

describe('Partial category permissions', () => {
  it('shows rename and delete without the read only notice to catalogue staff who cannot add', async () => {
    const viewer = access('viewer');
    session.access = {
      ...viewer,
      subscribedApps: ['menu', 'erp'],
      apps: [
        ...viewer.apps,
        {
          appId: 'erp',
          licensed: true,
          hasAccess: true,
          permissions: ['erp:products:view', 'erp:products:edit', 'erp:products:delete'],
          permissionScopes: {},
          sources: ['explicit'],
        },
      ],
    };
    renderCategories();
    expect(await screen.findByRole('button', { name: 'Rename Coffee' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Delete Coffee' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Add category' })).not.toBeInTheDocument();
    expect(
      screen.queryByText('Only people who can edit the menu can change categories.')
    ).not.toBeInTheDocument();
  });
});

describe('A name taken by someone else meanwhile', () => {
  const taken = () =>
    new ApiError(409, JSON.stringify({ message: 'taken', code: 'category_name_taken' }));

  it('refreshes the list when the server refuses a rename', async () => {
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Rename Pastry' }));
    api.updateCategory.mockRejectedValueOnce(taken());
    fireEvent.change(screen.getByLabelText('New name for Pastry'), {
      target: { value: 'Bakery' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'A category with this name already exists.'
    );
    await waitFor(() => expect(api.listCategories).toHaveBeenCalledTimes(2));
  });

  it('refreshes the list when the server refuses a new category', async () => {
    renderCategories();
    await screen.findByText('Coffee');
    api.createCategory.mockRejectedValueOnce(taken());
    fireEvent.change(nameField(), { target: { value: 'Bakery' } });
    fireEvent.click(addButton());
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'A category with this name already exists.'
    );
    await waitFor(() => expect(api.listCategories).toHaveBeenCalledTimes(2));
  });
});

describe('Ordering categories', () => {
  const names = () =>
    within(screen.getByRole('list', { name: 'Categories' }))
      .getAllByRole('listitem')
      .map((row) => row.querySelector('p')?.textContent);
  const tea = { id: '3', ownerId: '71', name: 'Tea', description: '' };

  it('moves a category and sends the whole new order', async () => {
    api.listCategories.mockResolvedValue(page([coffee, pastry, tea]));
    renderCategories();
    expect(await screen.findByRole('button', { name: 'Move Coffee up' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Move Tea down' })).toBeDisabled();
    api.listCategories.mockResolvedValue(page([coffee, tea, pastry]));
    fireEvent.click(screen.getByRole('button', { name: 'Move Tea up' }));
    await waitFor(() => expect(names()).toEqual(['Coffee', 'Tea', 'Pastry']));
    expect(api.reorderCategories).toHaveBeenCalledWith({
      body: { categoryIds: ['1', '3', '2'] },
    });
  });

  it('puts the list back and refreshes it when a category was added or deleted meanwhile', async () => {
    api.reorderCategories.mockRejectedValueOnce(
      new ApiError(409, JSON.stringify({ message: 'changed', code: 'category_list_changed' }))
    );
    renderCategories();
    fireEvent.click(await screen.findByRole('button', { name: 'Move Coffee down' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The categories changed meanwhile. The list is refreshed, try again.'
    );
    await waitFor(() => expect(names()).toEqual(['Coffee', 'Pastry']));
    await waitFor(() => expect(api.listCategories.mock.calls.length).toBeGreaterThanOrEqual(2));
  });

  it('labels the move buttons in Arabic', async () => {
    renderCategories('ar');
    expect(await screen.findByRole('button', { name: 'نقل Coffee إلى الأسفل' })).toBeEnabled();
  });
});
