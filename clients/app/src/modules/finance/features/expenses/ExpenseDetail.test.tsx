import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import ExpenseDetail from './ExpenseDetail';
import { initTestI18n } from '../../shared/testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const expense = {
  id: 'EXP-1',
  categoryId: null,
  description: 'Office supplies',
  amount: 42,
  currency: 'USD',
  vendor: 'Acme',
  receiptUrl: null,
  paymentMethod: 'Card',
  isTaxDeductible: true,
  taxAmount: 3.21,
  expenseDate: '2026-08-01',
  status: 'pending',
  notes: 'Keep this note',
};

const mocks = vi.hoisted(() => ({
  effectiveAccess: undefined as unknown,
  updateExpense: vi.fn(),
  refetchExpense: vi.fn(),
  signAssetUrl: vi.fn(),
  expenseQuery: {
    data: undefined as unknown,
    isLoading: false,
    isError: false,
    error: null as unknown,
    isFetching: false,
  },
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(
    (
      selector: (state: { user: { effectiveAccess: unknown }; effectiveAccess: unknown }) => unknown
    ) =>
      selector({
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    {
      getState: () => ({
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    }
  ),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ updateExpense: mocks.updateExpense }),
  getOneKitErrorMessage: (error: unknown, fallback: string) =>
    error instanceof Error ? error.message : fallback,
  signAssetUrl: mocks.signAssetUrl,
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('../../shared/lib/settings', () => ({
  useSettings: (select: (s: { currency: string }) => unknown) => select({ currency: 'USD' }),
}));

vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ id: 'EXP-1' }),
  useNavigate: () => vi.fn(),
}));

vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));

vi.mock('./useExpenseById', () => ({
  useExpenseById: () => ({
    ...mocks.expenseQuery,
    refetch: mocks.refetchExpense,
  }),
}));

vi.mock('./useExpenses', () => ({
  useExpenseCategories: () => ({ data: [] }),
  useDeleteExpense: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('../../shared/hooks/queries/useExpenses', () => ({
  useApproveExpense: () => ({ mutate: vi.fn(), isPending: false }),
  useRejectExpense: () => ({ mutate: vi.fn(), isPending: false }),
  useReviewRegisterExpense: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));

vi.mock('../../shared/components/MoneyDisplay', () => ({
  default: ({ amount }: { amount: number }) => <span>{amount}</span>,
}));

vi.mock('../../shared/components/Skeleton', () => ({ SkeletonRow: () => null }));
vi.mock('../../shared/components/ReceiptUpload', () => ({
  default: ({ onChange }: { onChange: (url: string | null) => void }) => (
    <button type="button" onClick={() => onChange('https://cdn.example/receipt.png')}>
      Attach receipt
    </button>
  ),
}));

beforeAll(async () => {
  await initTestI18n('en');
});

let queryClient: QueryClient;
const renderDetail = () =>
  render(
    <QueryClientProvider client={queryClient}>
      <ExpenseDetail />
    </QueryClientProvider>
  );

describe('ExpenseDetail', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    mocks.effectiveAccess = createEffectiveAccess('finance', {
      permissions: ['finance:expenses:view'],
    });
    mocks.updateExpense.mockResolvedValue({});
    mocks.refetchExpense.mockResolvedValue({ data: expense });
    Object.assign(mocks.expenseQuery, {
      data: expense,
      isLoading: false,
      isError: false,
      error: null,
      isFetching: false,
    });
  });

  it('hides Approve/Reject for a role without finance:expenses:approve', () => {
    mocks.effectiveAccess = createEffectiveAccess('finance', {
      permissions: ['finance:expenses:view'],
    });
    renderDetail();

    expect(screen.queryByText('Approve')).not.toBeInTheDocument();
    expect(screen.queryByText('Reject')).not.toBeInTheDocument();
  });

  it('shows Approve/Reject for admin', () => {
    mocks.effectiveAccess = createEffectiveAccess('finance', { isAdmin: true });
    renderDetail();

    expect(screen.getByText('Approve')).toBeInTheDocument();
    expect(screen.getByText('Reject')).toBeInTheDocument();
  });

  it('shows Approve/Reject for owner', () => {
    mocks.effectiveAccess = createEffectiveAccess('finance', { isOwner: true });
    renderDetail();

    expect(screen.getByText('Approve')).toBeInTheDocument();
    expect(screen.getByText('Reject')).toBeInTheDocument();
  });

  it('shows Approve, Reject and Delete for a Finance Manager', () => {
    mocks.effectiveAccess = createEffectiveAccess('finance', {
      permissions: ['finance:expenses:view', 'finance:expenses:create', 'finance:expenses:approve'],
    });
    renderDetail();

    expect(screen.getByText('Approve')).toBeInTheDocument();
    expect(screen.getByText('Reject')).toBeInTheDocument();
    expect(screen.getByText('Delete')).toBeInTheDocument();
  });

  it('offers no Delete or receipt change to a member who cannot change expenses', () => {
    renderDetail();

    expect(screen.queryByText('Delete')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Attach receipt' })).not.toBeInTheDocument();
    expect(screen.getByText('No receipt attached.')).toBeInTheDocument();
  });

  it('persists a receipt change before updating the displayed value', async () => {
    mocks.effectiveAccess = createEffectiveAccess('finance', {
      permissions: ['finance:expenses:view', 'finance:expenses:create'],
    });
    const invalidateSpy = vi.spyOn(queryClient, 'invalidateQueries');
    renderDetail();

    fireEvent.click(screen.getByRole('button', { name: 'Attach receipt' }));

    await waitFor(() =>
      expect(mocks.updateExpense).toHaveBeenCalledWith({
        id: 'EXP-1',
        body: {
          categoryId: undefined,
          amount: 42,
          currency: 'USD',
          description: 'Office supplies',
          vendor: 'Acme',
          receiptUrl: 'https://cdn.example/receipt.png',
          paymentMethod: 'Card',
          isTaxDeductible: true,
          taxAmount: 3.21,
          notes: 'Keep this note',
          expenseDate: '2026-08-01',
        },
      })
    );
    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ['finance', 'expenses'] });
    expect(mocks.refetchExpense).toHaveBeenCalled();
  });

  it('shows a retry state instead of an endless skeleton when detail loading fails', () => {
    Object.assign(mocks.expenseQuery, {
      data: undefined,
      isLoading: false,
      isError: true,
      error: new Error('Expense not found'),
      isFetching: false,
    });

    renderDetail();

    expect(screen.getByRole('alert')).toHaveTextContent('Expense not found');
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(mocks.refetchExpense).toHaveBeenCalledTimes(1);
  });

  it('names the supplier paid, once', () => {
    mocks.expenseQuery.data = {
      ...expense,
      vendor: 'Fresh Farms',
      supplierId: '501',
      supplierName: 'Fresh Farms',
    };
    renderDetail();

    expect(screen.getByText('Supplier')).toBeInTheDocument();
    expect(screen.getAllByText('Fresh Farms')).toHaveLength(1);
    expect(screen.queryByText('Vendor')).not.toBeInTheDocument();
  });

  it('signs a bare CDN receipt link on an approved expense', async () => {
    const bare = 'https://api.voxire.com/files/0f1e2d3c-4b5a-4678-9abc-def012345678';
    const expiresAt = Math.floor(Date.now() / 1000) + 7200;
    const signed = `${bare}?expires=${expiresAt}&sig=abc`;
    mocks.signAssetUrl.mockResolvedValue({ url: signed, expiresAt });
    mocks.expenseQuery.data = { ...expense, status: 'approved', receiptUrl: bare };

    renderDetail();

    await waitFor(() =>
      expect(screen.getByRole('link', { name: /view receipt/i })).toHaveAttribute('href', signed)
    );
  });

  it('signs the receipt link a member who cannot change the expense views', async () => {
    const bare = 'https://api.voxire.com/files/0f1e2d3c-4b5a-4678-9abc-def012345678';
    const expiresAt = Math.floor(Date.now() / 1000) + 7200;
    const signed = `${bare}?expires=${expiresAt}&sig=abc`;
    mocks.signAssetUrl.mockResolvedValue({ url: signed, expiresAt });
    mocks.expenseQuery.data = { ...expense, receiptUrl: bare };

    renderDetail();

    await waitFor(() =>
      expect(screen.getByRole('link', { name: /view receipt/i })).toHaveAttribute('href', signed)
    );
  });
});
