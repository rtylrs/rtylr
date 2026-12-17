import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ExpenseDetail from './ExpenseDetail';
import type { ExpenseDetail as ExpenseData, RegisterDetails } from './useExpenseById';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  permissions: [] as string[],
  expense: undefined as unknown,
  review: vi.fn(),
  reviewing: false,
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({}),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
  signAssetUrl: vi.fn(),
  toFiniteNumber: (value: unknown) => Number(value ?? 0),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('../../shared/lib/settings', () => ({
  useSettings: (select: (s: { currency: string }) => unknown) => select({ currency: 'USD' }),
}));
vi.mock('../../shared/lib/financePermissions', () => ({
  canFinancePermission: (permission: string) => mocks.permissions.includes(permission),
}));
vi.mock('../../../../shared/hooks/useSignedAssetUrl', () => ({
  useSignedAssetUrl: (url: string | null) => ({ url }),
}));
vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ id: '7' }),
  useNavigate: () => vi.fn(),
  Link: ({ children }: { children?: React.ReactNode }) => <a href="#">{children}</a>,
}));
vi.mock('./useExpenseById', () => ({
  useExpenseById: () => ({
    data: mocks.expense,
    isLoading: false,
    isError: false,
    refetch: vi.fn(),
  }),
}));
vi.mock('./useExpenses', () => ({
  useExpenseCategories: () => ({
    data: [
      { id: 11, name: 'Cleaning', color: '' },
      { id: 12, name: 'Food', color: '' },
    ],
  }),
  useDeleteExpense: () => ({ mutate: vi.fn(), isPending: false }),
}));
vi.mock('../../shared/hooks/queries/useExpenses', () => ({
  useApproveExpense: () => ({ mutate: vi.fn(), isPending: false }),
  useRejectExpense: () => ({ mutate: vi.fn(), isPending: false }),
  useReviewRegisterExpense: () => ({ mutate: mocks.review, isPending: mocks.reviewing }),
}));
vi.mock('../../shared/components/ReceiptUpload', () => ({
  default: () => <div>receipt upload</div>,
}));

const register: RegisterDetails = {
  cashierName: 'Rana',
  locationName: 'Hamra',
  baseCurrency: 'USD',
  needsRate: false,
  reviewedByName: '',
  reviewedAt: null,
  reviewReason: '',
};

const valued: ExpenseData = {
  id: '7',
  description: 'Ice',
  categoryId: 11,
  amount: 11.17,
  currency: 'USD',
  vendor: 'Corner shop',
  reference: 'R-1',
  paymentMethod: 'cash',
  receiptUrl: 'https://files.example/r.jpg',
  expenseDate: '2026-12-15',
  status: 'approved',
  sourceType: 'pos_register_entry',
  reviewStatus: 'pending',
  reviewVersion: 0,
  originalAmount: 1000000,
  originalCurrency: 'LBP',
  exchangeRate: '89500',
  register,
};

const unvalued: ExpenseData = {
  ...valued,
  amount: 1000000,
  currency: 'LBP',
  status: 'pending',
  exchangeRate: null,
  register: { ...register, needsRate: true },
};

function open(expense: ExpenseData): void {
  mocks.expense = expense;
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ExpenseDetail />
    </QueryClientProvider>
  );
}

const button = (name: string) => screen.queryByRole('button', { name });

describe('an expense from the register', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.permissions = ['finance:expenses:approve'];
    mocks.reviewing = false;
    await initTestI18n('en');
  });

  it('shows who paid it, where, what was paid, the rate and the receipt', () => {
    open(valued);
    const card = within(screen.getByRole('region', { name: 'At the register' }));
    for (const text of ['Rana', 'Hamra', 'LBP 1,000,000.00', '89500', 'R-1'])
      expect(card.getByText((shown) => shown.replace(/\u00a0/g, ' ') === text)).toBeInTheDocument();
    expect(card.getByText('Exchange rate, LBP for 1 USD')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'View receipt' })).toHaveAttribute(
      'href',
      'https://files.example/r.jpg'
    );
    expect(screen.queryByText('receipt upload')).not.toBeInTheDocument();
  });

  it('offers Confirm and Correct, and nothing the server refuses', () => {
    open(valued);
    for (const refused of ['Approve', 'Reject', 'Delete'])
      expect(button(refused)).not.toBeInTheDocument();
    expect(
      screen.getByText(/it cannot be rejected yet, edited here or deleted/)
    ).toBeInTheDocument();

    fireEvent.click(button('Confirm')!);
    expect(mocks.review).toHaveBeenCalledWith({ id: '7', version: 0 });
  });

  it('says it is to review, and not approved, until a manager has looked at it', () => {
    open(valued);
    expect(screen.getByText('To review')).toBeInTheDocument();
    expect(screen.queryByText('Approved')).not.toBeInTheDocument();
  });

  it('has no buttons for someone who may not approve', () => {
    mocks.permissions = ['finance:expenses:view', 'finance:expenses:create'];
    for (const expense of [valued, unvalued]) {
      open(expense);
      for (const name of ['Confirm', 'Correct', 'Approve', 'Reject', 'Delete'])
        expect(button(name)).not.toBeInTheDocument();
    }
  });

  it('takes one answer at a time', () => {
    mocks.reviewing = true;
    open(valued);
    expect(button('Confirm')).toBeDisabled();
    expect(button('Correct')).toBeDisabled();
  });

  it('asks for a rate before an expense with no value can be reviewed', () => {
    open(unvalued);
    expect(button('Confirm')).not.toBeInTheDocument();
    expect(screen.getByText('No value yet')).toBeInTheDocument();
    expect(screen.getByText(/no value in your business currency yet/)).toBeInTheDocument();

    fireEvent.click(button('Correct')!);
    const dialog = within(screen.getByRole('dialog', { name: 'Correct the expense' }));
    const rate = dialog.getByLabelText('Exchange rate, LBP for 1 USD');
    fireEvent.change(dialog.getByLabelText('Reason for the correction'), {
      target: { value: 'Rate of the day' },
    });
    for (const wrong of ['', '0', '٠', '-3', '89,500', '٨٩,٥٠٠', '1,234,5', 'abc']) {
      fireEvent.change(rate, { target: { value: wrong } });
      fireEvent.click(dialog.getByRole('button', { name: 'Save correction' }));
      expect(dialog.getByRole('alert')).toHaveTextContent('Enter the exchange rate as a number');
    }
    expect(mocks.review).not.toHaveBeenCalled();

    fireEvent.change(rate, { target: { value: '89500' } });
    expect(dialog.getByText(/The expense will be worth about .?\$11\.17.?\./)).toBeInTheDocument();
    fireEvent.click(dialog.getByRole('button', { name: 'Save correction' }));
    expect(mocks.review.mock.calls[0][0]).toEqual({
      id: '7',
      version: 0,
      correction: {
        categoryId: 11,
        description: 'Ice',
        vendor: 'Corner shop',
        reference: 'R-1',
        exchangeRate: '89500',
        reason: 'Rate of the day',
      },
    });
  });

  it.each([
    ['3,25', '3.25'],
    ['٨٩٥٠٠', '89500'],
    ['٣٫٢٥', '3.25'],
    ['۸۹۵۰۰', '89500'],
  ])('takes the rate %s typed on a French or Arabic keyboard', (typed, sent) => {
    open(unvalued);
    fireEvent.click(button('Correct')!);
    const dialog = within(screen.getByRole('dialog'));
    fireEvent.change(dialog.getByLabelText('Exchange rate, LBP for 1 USD'), {
      target: { value: typed },
    });
    fireEvent.change(dialog.getByLabelText('Reason for the correction'), {
      target: { value: 'Rate of the day' },
    });
    fireEvent.click(dialog.getByRole('button', { name: 'Save correction' }));
    expect(mocks.review.mock.calls[0][0].correction.exchangeRate).toBe(sent);
  });

  it('previews the value the server will save, to the last half cent', () => {
    open({
      ...unvalued,
      amount: 0.207,
      currency: 'KWD',
      originalAmount: 0.207,
      originalCurrency: 'KWD',
    });
    fireEvent.click(button('Correct')!);
    const dialog = within(screen.getByRole('dialog'));
    fireEvent.change(dialog.getByLabelText('Exchange rate, KWD for 1 USD'), {
      target: { value: '0.92' },
    });
    expect(dialog.getByText(/worth about .?\$0\.23/)).toBeInTheDocument();
  });

  it('corrects the category with a reason, and sends no rate that was not touched', () => {
    open(valued);
    fireEvent.click(button('Correct')!);
    const dialog = within(screen.getByRole('dialog'));
    fireEvent.change(dialog.getByLabelText('Category'), { target: { value: '12' } });
    fireEvent.change(dialog.getByLabelText('Description'), { target: { value: ' ' } });
    fireEvent.click(dialog.getByRole('button', { name: 'Save correction' }));
    expect(dialog.getAllByRole('alert').map((node) => node.textContent)).toEqual([
      'Enter a description.',
      expect.stringContaining('Say why you are correcting it'),
    ]);
    expect(mocks.review).not.toHaveBeenCalled();

    fireEvent.change(dialog.getByLabelText('Description'), { target: { value: 'Ice cubes' } });
    fireEvent.change(dialog.getByLabelText('Reason for the correction'), {
      target: { value: 'Wrong category' },
    });
    fireEvent.click(dialog.getByRole('button', { name: 'Save correction' }));
    const [sent] = mocks.review.mock.calls[0];
    expect(sent.correction).toMatchObject({ categoryId: 12, description: 'Ice cubes' });
    expect(sent.correction).not.toHaveProperty('exchangeRate');
  });

  it('closes the form on a stale refusal, and keeps what was typed on any other', () => {
    open(valued);
    fireEvent.click(button('Correct')!);
    fireEvent.change(screen.getByLabelText('Reason for the correction'), {
      target: { value: 'Why' },
    });
    mocks.review.mockImplementationOnce((_review, { onError }) => onError({ code: 'other' }));
    fireEvent.click(button('Save correction')!);
    expect(screen.getByLabelText('Reason for the correction')).toHaveValue('Why');

    mocks.review.mockImplementationOnce((_review, { onError }) =>
      onError({ code: 'expense_review_stale' })
    );
    fireEvent.click(button('Save correction')!);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('takes no rate for an expense paid in the business currency', () => {
    open({ ...valued, originalAmount: null, originalCurrency: null, exchangeRate: null });
    fireEvent.click(button('Correct')!);
    expect(screen.queryByLabelText(/Exchange rate/)).not.toBeInTheDocument();
  });

  it('says who reviewed it and why, and can still be corrected', () => {
    open({
      ...valued,
      reviewStatus: 'approved',
      reviewVersion: 1,
      register: {
        ...register,
        reviewedByName: 'Nadia',
        reviewedAt: '2026-12-16T10:00:00Z',
        reviewReason: 'Wrong category',
      },
    });
    expect(screen.getByText(/Nadia/)).toBeInTheDocument();
    expect(screen.getByText('Wrong category')).toBeInTheDocument();
    expect(screen.getByText(/A manager reviewed this expense/)).toBeInTheDocument();
    expect(button('Confirm')).not.toBeInTheDocument();
    expect(button('Delete')).not.toBeInTheDocument();
    expect(button('Correct')).toBeInTheDocument();
  });

  it('keeps a dinar value whole', () => {
    open({
      ...valued,
      amount: 3.077,
      currency: 'KWD',
      register: { ...register, baseCurrency: 'KWD' },
    });
    // The header and the card say the same.
    expect(screen.getAllByText(/3\.077/)).toHaveLength(2);
    expect(screen.queryByText(/3\.08/)).not.toBeInTheDocument();
  });

  it.each([
    ['fr', 'Confirmer', 'Corriger', 'À la caisse'],
    ['ar', 'تأكيد', 'تصحيح', 'عند الصندوق'],
  ])('reads in %s', async (language, confirm, correct, title) => {
    await initTestI18n(language);
    open(valued);
    expect(button(confirm)).toBeInTheDocument();
    expect(button(correct)).toBeInTheDocument();
    expect(screen.getByRole('region', { name: title })).toBeInTheDocument();
  });
});
