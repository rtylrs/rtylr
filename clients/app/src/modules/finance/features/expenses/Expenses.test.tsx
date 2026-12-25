import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import Expenses from './Expenses';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  refetch: vi.fn(),
  useExpenseCategories: vi.fn(),
  useExpenses: vi.fn(),
  approve: vi.fn(),
  reject: vi.fn(),
  canApprove: false,
  exportCsv: vi.fn(),
  navigate: vi.fn(),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => mocks.navigate,
  Link: ({
    children,
    'aria-label': label,
  }: {
    children?: React.ReactNode;
    'aria-label'?: string;
  }) => (
    <a href="#" aria-label={label}>
      {children}
    </a>
  ),
}));
vi.mock('@voxire/ui', () => ({
  EmptyState: ({ title, description }: { title: string; description?: string }) => (
    <div>
      <h3>{title}</h3>
      <p>{description}</p>
    </div>
  ),
}));
vi.mock('../../shared/components/Skeleton', () => ({
  SkeletonRow: () => <div>loading</div>,
}));
vi.mock('../../shared/lib/settings', () => ({
  useSettings: (select: (s: { currency: string }) => unknown) => select({ currency: 'USD' }),
}));
vi.mock('../../shared/lib/financePermissions', () => ({
  canFinancePermission: () => mocks.canApprove,
}));
vi.mock('../../shared/lib/exports', () => ({ exportExpensesCsv: mocks.exportCsv }));
vi.mock('../../shared/hooks/queries/useExpenses', () => ({
  useApproveExpense: () => ({ mutate: mocks.approve, isPending: false }),
  useRejectExpense: () => ({ mutate: mocks.reject, isPending: false }),
}));
vi.mock('./useExpenses', () => ({
  useExpenses: mocks.useExpenses,
  useExpenseCategories: mocks.useExpenseCategories,
}));

const expense = (overrides: Record<string, unknown>) => ({
  id: '1',
  categoryId: 11,
  description: 'Phone number',
  amount: 35,
  currency: 'USD',
  vendor: '',
  paymentMethod: 'card',
  receiptUrl: '',
  expenseDate: '2026-10-19',
  status: 'pending',
  notes: '',
  ...overrides,
});

const withExpenses = (expenses: ReturnType<typeof expense>[]) =>
  mocks.useExpenses.mockReturnValue({
    isLoading: false,
    isError: false,
    refetch: mocks.refetch,
    data: { expenses, hasMore: false, page: 1, pageSize: expenses.length },
  });

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Expenses', () => {
  // Every figure is scoped to the month in view, which starts at today.
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-10-20T10:00:00'));
    vi.clearAllMocks();
    mocks.canApprove = false;
    mocks.useExpenseCategories.mockReturnValue({
      data: [
        { id: 11, name: 'Communications', color: '#14b8a6' },
        { id: 12, name: 'Rent', color: '#8b5cf6' },
      ],
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('shows the month as one consistent picture, without row ids or minus signs', () => {
    withExpenses([
      expense({ id: '1', vendor: 'Alfa' }),
      expense({
        id: '2',
        description: 'Office rent',
        categoryId: 12,
        amount: 900,
        status: 'approved',
        receiptUrl: 'https://x/r.png',
      }),
      expense({ id: '3', description: 'Taxi', amount: 500, status: 'rejected' }),
      expense({
        id: '4',
        description: 'Last month',
        amount: 70,
        expenseDate: '2026-09-30',
        status: 'approved',
      }),
    ]);

    render(<Expenses />);

    expect(screen.getByText('October 2026')).toBeInTheDocument();
    // Spent counts pending and approved, never rejected or September.
    expect(screen.getByText('$935.00')).toBeInTheDocument();
    expect(screen.getByText('2 expenses')).toBeInTheDocument();
    // The breakdown agrees with the month: Rent and Communications only.
    expect(screen.getByText('96%')).toBeInTheDocument();
    expect(screen.queryByText('Last month')).not.toBeInTheDocument();
    expect(screen.queryByText(/-\$/)).not.toBeInTheDocument();

    const row = screen.getByText('Phone number').closest('tr')!;
    expect(within(row).getByText('Alfa · Card')).toBeInTheDocument();
    expect(within(row).getByText('Pending')).toBeInTheDocument();
    expect(within(row).getByText('$35.00')).toBeInTheDocument();
    expect(within(row).queryByText('1')).not.toBeInTheDocument();
  });

  it('steps back a month and explains an empty one', () => {
    withExpenses([expense({ id: '1' })]);

    render(<Expenses />);
    fireEvent.click(screen.getByRole('button', { name: 'Next month' }));

    expect(screen.getByText('No expenses in November 2026')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'This month' }));
    expect(screen.getByText('Phone number')).toBeInTheDocument();
  });

  it('filters the table by search, status and the awaiting-approval card', () => {
    withExpenses([
      expense({ id: '1' }),
      expense({
        id: '2',
        description: 'Office rent',
        categoryId: 12,
        amount: 900,
        status: 'approved',
      }),
    ]);

    render(<Expenses />);
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search expenses' }), {
      target: { value: 'rent' },
    });
    expect(screen.queryByText('Phone number')).not.toBeInTheDocument();
    expect(screen.getByText('Office rent')).toBeInTheDocument();
    expect(screen.getByText('Showing 1 of 2 expenses this month.')).toBeInTheDocument();

    fireEvent.change(screen.getByRole('searchbox', { name: 'Search expenses' }), {
      target: { value: '' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Awaiting approval/ }));
    expect(screen.getByText('Phone number')).toBeInTheDocument();
    expect(screen.queryByText('Office rent')).not.toBeInTheDocument();
  });

  it('lets an approver approve a pending expense from the list', () => {
    mocks.canApprove = true;
    withExpenses([expense({ id: '7' })]);

    render(<Expenses />);
    fireEvent.click(screen.getByRole('button', { name: 'Approve Phone number' }));

    expect(mocks.approve).toHaveBeenCalledWith('7');
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('exports the rows in view with readable labels', () => {
    withExpenses([expense({ id: '1', vendor: 'Alfa' })]);

    render(<Expenses />);
    fireEvent.click(screen.getByRole('button', { name: /Export CSV/ }));

    expect(mocks.exportCsv).toHaveBeenCalledWith('expenses-2026-10.csv', [
      expect.objectContaining({
        description: 'Phone number',
        vendor: 'Alfa',
        category: 'Communications',
        paymentMethod: 'Card',
        status: 'Pending',
        amount: 35,
      }),
    ]);
  });

  const till = (overrides: Record<string, unknown>) =>
    expense({
      sourceType: 'pos_register_entry',
      reviewStatus: 'pending',
      reviewVersion: 0,
      status: 'approved',
      paymentMethod: 'cash',
      ...overrides,
    });

  it('lists what is left to review from every month behind one filter', () => {
    mocks.canApprove = true;
    withExpenses([
      till({ id: '1', description: 'Ice' }),
      till({ id: '2', description: 'Taxi', expenseDate: '2026-08-02' }),
      till({ id: '3', description: 'Soap', reviewStatus: 'approved' }),
      expense({ id: '4', description: 'Office rent' }),
    ]);

    render(<Expenses />);
    const filter = screen.getByRole('button', { name: 'From the register, to review (2)' });
    expect(filter).toHaveAttribute('aria-pressed', 'false');
    expect(screen.queryByText('Taxi')).not.toBeInTheDocument();

    fireEvent.click(filter);
    expect(filter).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText('Ice')).toBeInTheDocument();
    expect(screen.getByText('Taxi')).toBeInTheDocument();
    expect(screen.queryByText('Soap')).not.toBeInTheDocument();
    expect(screen.queryByText('Office rent')).not.toBeInTheDocument();
    // A month and its figures would not describe this list.
    expect(screen.queryByText('October 2026')).not.toBeInTheDocument();
    expect(screen.queryByText('Missing receipts')).not.toBeInTheDocument();

    fireEvent.click(filter);
    expect(screen.getByText('October 2026')).toBeInTheDocument();
    expect(screen.getByText('Office rent')).toBeInTheDocument();
  });

  it('offers a review, and neither Approve nor Reject, on an expense from the register', () => {
    mocks.canApprove = true;
    withExpenses([till({ id: '7', description: 'Ice', status: 'pending', currency: 'LBP' })]);

    render(<Expenses />);
    const row = screen.getByText('Ice').closest('tr')!;
    expect(within(row).getByRole('link', { name: 'Review Ice' })).toBeInTheDocument();
    expect(within(row).getByText('Register · Cash')).toBeInTheDocument();
    expect(within(row).queryByRole('button')).not.toBeInTheDocument();
  });

  it('shows a dinar expense from the register with all its decimals', () => {
    withExpenses([till({ id: '7', description: 'Ice', amount: 3.077, currency: 'KWD' })]);

    render(<Expenses />);
    const row = screen.getByText('Ice').closest('tr')!;
    expect(within(row).getByText(/3\.077/)).toBeInTheDocument();
    // The card above the list adds up what the rows show.
    expect(screen.getAllByText(/3\.077/).length).toBeGreaterThan(1);
    expect(screen.queryByText(/3\.08/)).not.toBeInTheDocument();
  });

  it('shows a reader without the permission that it is to review, with no link to do it', () => {
    withExpenses([till({ id: '7', description: 'Ice' })]);

    render(<Expenses />);
    const row = screen.getByText('Ice').closest('tr')!;
    expect(within(row).getByText('To review')).toBeInTheDocument();
    expect(within(row).queryByRole('link', { name: 'Review Ice' })).not.toBeInTheDocument();
  });

  it('says how a rejected expense ended, in the list and in the export', () => {
    withExpenses([
      till({ id: '7', description: 'Ice', status: 'rejected', reviewStatus: 'settled' }),
      till({ id: '8', description: 'Taxi', reviewStatus: 'written_off' }),
    ]);

    render(<Expenses />);
    const badge = (description: string) => within(screen.getByText(description).closest('tr')!);
    expect(badge('Ice').getByText('Settled')).toBeInTheDocument();
    expect(badge('Taxi').getByText('Written off')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /Export/ }));
    const [, rows] = mocks.exportCsv.mock.calls[0] as [string, { status: string }[]];
    expect(rows.map((row) => row.status).sort()).toEqual(['Settled', 'Written off']);
  });

  it('has no register filter when nothing is left to review', () => {
    withExpenses([till({ id: '7', reviewStatus: 'approved' }), expense({ id: '8' })]);
    render(<Expenses />);
    expect(screen.queryByRole('button', { name: /From the register/ })).not.toBeInTheDocument();
  });

  it('names the supplier in its own column and filters the table by it', () => {
    withExpenses([
      expense({ id: '1', description: 'Eggs', supplierId: '501', supplierName: 'Fresh Farms' }),
      expense({ id: '2', description: 'Milk', supplierId: '502', supplierName: 'Milk Co' }),
      expense({ id: '3', description: 'Stamps', vendor: 'Post office' }),
      expense({ id: '4', description: 'Flour', supplierId: '503', supplierName: '' }),
    ]);

    render(<Expenses />);
    const eggs = screen.getByText('Eggs').closest('tr')!;
    expect(within(eggs).getByText('Fresh Farms')).toBeInTheDocument();
    const flour = screen.getByText('Flour').closest('tr')!;
    expect(within(flour).getByText('Deleted supplier')).toBeInTheDocument();
    const stamps = screen.getByText('Stamps').closest('tr')!;
    expect(within(stamps).getByText('Post office · Card')).toBeInTheDocument();

    const filter = screen.getByRole('combobox', { name: 'Supplier' });
    expect(
      within(filter)
        .getAllByRole('option')
        .map((o) => o.textContent)
    ).toEqual(['All suppliers', 'Deleted supplier', 'Fresh Farms', 'Milk Co']);
    fireEvent.change(filter, { target: { value: '501' } });
    expect(screen.getByText('Eggs')).toBeInTheDocument();
    expect(screen.queryByText('Milk')).not.toBeInTheDocument();
    expect(screen.queryByText('Stamps')).not.toBeInTheDocument();
    expect(screen.getByText('Showing 1 of 4 expenses this month.')).toBeInTheDocument();
  });

  it('finds an expense by its supplier name', () => {
    withExpenses([
      expense({ id: '1', description: 'Eggs', supplierId: '501', supplierName: 'Fresh Farms' }),
      expense({ id: '2', description: 'Stamps' }),
    ]);

    render(<Expenses />);
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search expenses' }), {
      target: { value: 'farms' },
    });
    expect(screen.getByText('Eggs')).toBeInTheDocument();
    expect(screen.queryByText('Stamps')).not.toBeInTheDocument();
  });

  it('has no supplier filter when no expense names a supplier', () => {
    withExpenses([expense({ id: '1' })]);
    render(<Expenses />);
    expect(screen.queryByRole('combobox', { name: 'Supplier' })).not.toBeInTheDocument();
  });

  it('shows a retryable failure instead of a zero total', () => {
    mocks.useExpenses.mockReturnValue({
      isLoading: false,
      isError: true,
      refetch: mocks.refetch,
      data: undefined,
    });

    render(<Expenses />);

    expect(screen.getByRole('alert')).toHaveTextContent('Something went wrong');
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(mocks.refetch).toHaveBeenCalled();
    expect(screen.queryByText('$0.00')).not.toBeInTheDocument();
  });
});
