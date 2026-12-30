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
  accounts: { data: undefined as unknown, isError: false },
  accountsFor: vi.fn(),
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
vi.mock('../../shared/hooks/useSettleAccounts', () => ({
  useSettleAccounts: (currency: string, enabled: boolean) => {
    mocks.accountsFor(currency, enabled);
    return mocks.accounts;
  },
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

const rejected: ExpenseData = {
  ...valued,
  status: 'rejected',
  reviewStatus: 'rejected',
  reviewVersion: 1,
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
    mocks.accounts = { data: [{ id: '31', name: '1010 Bank' }], isError: false };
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

  it('offers Reject, Confirm and Correct, and nothing the server refuses', () => {
    open(valued);
    for (const refused of ['Approve', 'Settle', 'Write off', 'Delete'])
      expect(button(refused)).not.toBeInTheDocument();
    expect(button('Reject')).toBeInTheDocument();
    expect(screen.getByText(/it cannot be edited here or deleted/)).toBeInTheDocument();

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
    for (const expense of [valued, unvalued, rejected]) {
      open(expense);
      for (const name of [
        'Confirm',
        'Correct',
        'Approve',
        'Reject',
        'Settle',
        'Write off',
        'Delete',
      ])
        expect(button(name)).not.toBeInTheDocument();
    }
  });

  it('takes one answer at a time', () => {
    mocks.reviewing = true;
    open(valued);
    expect(button('Confirm')).toBeDisabled();
    expect(button('Correct')).toBeDisabled();
    expect(button('Reject')).toBeDisabled();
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

describe('rejecting, settling and writing off', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.permissions = ['finance:expenses:approve'];
    mocks.reviewing = false;
    mocks.accounts = { data: [{ id: '31', name: '1010 Bank' }], isError: false };
    await initTestI18n('en');
  });

  const dialog = () => within(screen.getByRole('dialog'));
  const because = (reason: string) =>
    fireEvent.change(dialog().getByLabelText('Reason'), { target: { value: reason } });
  const send = (name: string) => fireEvent.click(dialog().getByRole('button', { name }));

  it('says what rejecting does, and rejects with a reason', () => {
    open(valued);
    fireEvent.click(button('Reject')!);
    expect(dialog().getByText(/kept as money to recover/)).toHaveTextContent(/LBP.1,000,000\.00/);
    send('Reject expense');
    expect(dialog().getByRole('alert')).toHaveTextContent('Say why.');
    expect(mocks.review).not.toHaveBeenCalled();

    because(' Not a business cost ');
    send('Reject expense');
    expect(mocks.review.mock.calls[0][0]).toEqual({
      id: '7',
      version: 0,
      decision: { action: 'reject', reason: 'Not a business cost' },
    });
    expect(mocks.accountsFor).toHaveBeenLastCalledWith('LBP', false);
  });

  it('can still reject a confirmed expense', () => {
    open({ ...valued, reviewStatus: 'approved', reviewVersion: 1 });
    fireEvent.click(button('Reject')!);
    because('Not ours');
    send('Reject expense');
    expect(mocks.review.mock.calls[0][0].version).toBe(1);
  });

  it('settles a rejected expense to Cash, or to the account chosen', () => {
    open(rejected);
    for (const over of ['Confirm', 'Correct', 'Reject'])
      expect(button(over)).not.toBeInTheDocument();
    expect(screen.getByText('Rejected')).toBeInTheDocument();
    fireEvent.click(button('Settle')!);
    const account = dialog().getByLabelText('Where the money went');
    expect(
      within(account)
        .getAllByRole('option')
        .map((o) => o.textContent)
    ).toEqual(['Cash (LBP)', '1010 Bank']);
    expect(mocks.accountsFor).toHaveBeenLastCalledWith('LBP', true);
    because('Returned');
    send('Settle expense');
    fireEvent.change(account, { target: { value: '31' } });
    send('Settle expense');
    expect(mocks.review.mock.calls.map(([sent]) => sent.decision)).toEqual([
      { action: 'settle', reason: 'Returned' },
      { action: 'settle', reason: 'Returned', accountId: '31' },
    ]);
  });

  it('names the currency that was paid, even after the business changes its own', () => {
    open({
      ...rejected,
      amount: 40,
      originalAmount: null,
      originalCurrency: null,
      exchangeRate: null,
      register: { ...register, baseCurrency: 'LBP' },
    });
    fireEvent.click(button('Settle')!);
    expect(mocks.accountsFor).toHaveBeenLastCalledWith('USD', true);
    expect(dialog().getByText(/\$40\.00/)).toBeInTheDocument();
  });

  it('still settles to Cash when the accounts cannot be read', () => {
    mocks.accounts = { data: undefined, isError: true };
    open(rejected);
    fireEvent.click(button('Settle')!);
    expect(dialog().getByText(/You can still settle to Cash/)).toBeInTheDocument();
    because('Returned');
    send('Settle expense');
    expect(mocks.review).toHaveBeenCalledTimes(1);
  });

  it('writes off a rejected expense, and asks for a rate only when it has no value', () => {
    open(rejected);
    fireEvent.click(button('Write off')!);
    expect(dialog().getByText(/reports count it as a cost/)).toBeInTheDocument();
    expect(dialog().queryByLabelText(/Exchange rate/)).not.toBeInTheDocument();
    because('Cashier left');
    send('Write off expense');
    expect(mocks.review.mock.calls[0][0]).toEqual({
      id: '7',
      version: 1,
      decision: { action: 'write_off', reason: 'Cashier left' },
    });
  });

  it('values an expense with no value as it is written off', () => {
    open({ ...rejected, amount: 1000000, currency: 'LBP', register: unvalued.register });
    fireEvent.click(button('Write off')!);
    because('Cashier left');
    send('Write off expense');
    expect(dialog().getByRole('alert')).toHaveTextContent('Enter the exchange rate');
    fireEvent.change(dialog().getByLabelText('Exchange rate, LBP for 1 USD'), {
      target: { value: '89500' },
    });
    send('Write off expense');
    expect(mocks.review.mock.calls[0][0].decision.exchangeRate).toBe('89500');
  });

  it.each([
    ['expense_review_stale', false],
    ['register_expense_settled', false],
    ['register_expense_written_off', false],
    ['settle_account_invalid', true],
  ])('after the refusal %s, keeps the form open: %s', (code, stays) => {
    open(rejected);
    fireEvent.click(button('Settle')!);
    because('Returned');
    mocks.review.mockImplementationOnce((_review, { onError }) => onError({ code }));
    send('Settle expense');
    expect(screen.queryByRole('dialog') !== null).toBe(stays);
  });

  it.each([
    ['settled', 'rejected', 'Settled', /its money came back/],
    ['written_off', 'approved', 'Written off', /did not come back\. Reports count it as a cost/],
    ['voided', 'rejected', 'Rejected', /entry was voided/],
  ])('has nothing left to do once %s', (reviewStatus, status, badge, explained) => {
    open({ ...rejected, reviewStatus, status, reviewVersion: 2 });
    expect(screen.getByText(badge)).toBeInTheDocument();
    expect(screen.getByText(explained)).toBeInTheDocument();
    for (const over of ['Confirm', 'Correct', 'Reject', 'Settle', 'Write off', 'Delete'])
      expect(button(over)).not.toBeInTheDocument();
  });

  it.each([
    ['voided', 'wrong_amount', 'Wrong amount'],
    ['voided', 'Wrong till', 'Wrong till'],
    ['rejected', 'wrong_amount', 'Wrong amount'],
    ['rejected', 'entered_by_mistake: Typed twice', 'Entered by mistake: Typed twice'],
    ['rejected', 'أُدخل بالخطأ', 'أُدخل بالخطأ'],
    ['rejected', 'Wrong till: Typed 25', 'Wrong till: Typed 25'],
    ['settled', 'other', 'other'],
  ])('says why a %s entry was decided: %s', (reviewStatus, reviewReason, shown) => {
    open({ ...rejected, reviewStatus, reviewVersion: 2, register: { ...register, reviewReason } });
    expect(screen.getByText(shown)).toBeInTheDocument();
  });

  it.each([
    ['fr', 'Régler', 'Passer en perte', /argent revient/],
    ['ar', 'تسوية', 'شطب', /عندما يعود المبلغ/],
  ])('reads in %s', async (language, settle, writeOff, explained) => {
    await initTestI18n(language);
    open(rejected);
    expect(button(settle)).toBeInTheDocument();
    expect(button(writeOff)).toBeInTheDocument();
    expect(screen.getByText(explained)).toBeInTheDocument();
  });
});
