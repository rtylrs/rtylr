import React from 'react';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi, beforeAll } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import Categories from './Categories';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  useCategories: vi.fn(),
  createCategory: vi.fn(),
  createState: { isPending: false },
  deleteCategory: vi.fn(),
  updateCategory: vi.fn(),
  toastError: vi.fn(),
}));

let access = createEffectiveAccess('erp', { isAdmin: true });
vi.mock('../../../../shared/stores/userStore', () => ({ useUserStore: () => access }));

vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: mocks.toastError } }));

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

vi.mock('./useCategories', () => ({
  useCategories: mocks.useCategories,
  useCreateCategory: () => ({
    mutateAsync: mocks.createCategory,
    // The real mutation object is stable and reports live pending state.
    get isPending() {
      return mocks.createState.isPending;
    },
  }),
  useDeleteCategory: () => ({ mutateAsync: mocks.deleteCategory, isPending: false }),
  useUpdateCategory: () => ({ mutate: mocks.updateCategory, isPending: false }),
}));

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Categories empty state', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.createCategory.mockReset();
    mocks.createState.isPending = false;
    mocks.useCategories.mockReturnValue({ data: [], isLoading: false });
  });

  it('shows the illustration and empty copy, and focuses the new-category input on CTA click', () => {
    render(<Categories />);

    const title = screen.getByText('No categories yet');
    expect(title).toBeInTheDocument();
    expect(screen.getByText('Create your first category to organize products')).toBeInTheDocument();

    const emptyState = title.parentElement as HTMLElement;
    fireEvent.click(within(emptyState).getByRole('button', { name: 'Add Category' }));

    expect(screen.getByPlaceholderText('New category name…')).toHaveFocus();
  });

  it('does not show the empty state when categories exist', () => {
    mocks.useCategories.mockReturnValue({
      data: [{ id: 'c1', name: 'Beverages' }],
      isLoading: false,
    });

    render(<Categories />);

    expect(screen.queryByText('No categories yet')).not.toBeInTheDocument();
  });
});

describe('Categories create submission', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.createCategory.mockReset();
    mocks.createState.isPending = false;
    mocks.useCategories.mockReturnValue({ data: [], isLoading: false });
  });

  it('creates only one category when Enter is pressed again while the first create is in flight', async () => {
    let resolveCreate!: (value: unknown) => void;
    mocks.createCategory.mockImplementation(() => {
      mocks.createState.isPending = true;
      return new Promise((resolve) => {
        resolveCreate = resolve;
      });
    });

    render(<Categories />);
    const input = screen.getByPlaceholderText('New category name…');
    fireEvent.change(input, { target: { value: 'Beverages' } });

    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.keyDown(input, { key: 'Enter' });

    expect(mocks.createCategory).toHaveBeenCalledTimes(1);

    resolveCreate({ categoryId: 'c2' });
    await waitFor(() => expect(input).toHaveValue(''));
  });
});

describe('Categories write failures', () => {
  // The hooks no longer toast in English, so the screen must say it.
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.useCategories.mockReturnValue({
      data: [{ id: 'c1', name: 'Beverages', description: '' }],
      isLoading: false,
    });
  });

  beforeEach(() => {
    access = createEffectiveAccess('erp', { isAdmin: true });
  });

  it('keeps rename available without offering deletion to an ERP manager', () => {
    access = createEffectiveAccess('erp', {
      permissions: ['erp:products:view', 'erp:products:create', 'erp:products:edit'],
    });
    render(<Categories />);
    expect(screen.getByRole('button', { name: 'Edit category' })).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });

  it('allows menu editors to confirm category deletion', async () => {
    access = createEffectiveAccess('menu', { permissions: ['menu:menus:edit'] });
    render(<Categories />);
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    fireEvent.click(
      within(screen.getByTestId('confirm-modal')).getByRole('button', { name: 'Delete' })
    );
    await waitFor(() => expect(mocks.deleteCategory).toHaveBeenCalledWith('c1'));
  });

  it('shows a translated error when a rename fails', () => {
    mocks.updateCategory.mockImplementation((_vars: unknown, options: { onError?: () => void }) =>
      options.onError?.()
    );
    render(<Categories />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit category' }));
    fireEvent.keyDown(screen.getByDisplayValue('Beverages'), { key: 'Enter' });
    expect(mocks.toastError).toHaveBeenCalledWith('Failed to update category');
  });

  it('shows a translated error when a delete fails', async () => {
    mocks.deleteCategory.mockRejectedValue(new Error('refused'));
    render(<Categories />);
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    fireEvent.click(
      within(screen.getByTestId('confirm-modal')).getByRole('button', { name: 'Delete' })
    );
    await waitFor(() => expect(mocks.toastError).toHaveBeenCalledWith('Failed to delete category'));
  });
});
