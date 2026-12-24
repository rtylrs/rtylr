// @vitest-environment happy-dom
import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { bankTransactionsMock, bankAccountsMock, canFinancePermissionMock, createBankAccountMock } =
  vi.hoisted(() => ({
    bankTransactionsMock: vi.fn(),
    bankAccountsMock: vi.fn(),
    canFinancePermissionMock: vi.fn(),
    createBankAccountMock: vi.fn(),
  }));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: (selector: (state: { user: null; role: string }) => unknown) =>
    selector({ user: null, role: 'viewer' }),
}));

vi.mock('../../shared/lib/financePermissions', () => ({
  canFinancePermission: (...args: unknown[]) => canFinancePermissionMock(...args),
}));

vi.mock('../../shared/hooks/useBankAccounts', () => ({
  useBankAccounts: () => bankAccountsMock(),
  useBankTransactions: (...args: unknown[]) => bankTransactionsMock(...args),
  useCreateBankAccount: () => createBankAccountMock(),
}));

vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ subtitle, actions }: { subtitle?: React.ReactNode; actions?: React.ReactNode }) => (
    <div>
      <div>{subtitle}</div>
      {actions}
    </div>
  ),
}));

vi.mock('../../shared/components/MoneyDisplay', () => ({
  default: ({ amount, currency }: { amount?: number; currency?: string }) => (
    <span data-currency={currency}>{(amount ?? 0).toFixed(2)}</span>
  ),
}));

vi.mock('../../shared/components/Skeleton', () => ({
  SkeletonRow: () => <div role="status" aria-label="loading" />,
}));

vi.mock('../../shared/components/Modal', () => ({
  default: ({
    open,
    children,
    footer,
  }: {
    open: boolean;
    children?: React.ReactNode;
    footer?: React.ReactNode;
  }) =>
    open ? (
      <div role="dialog">
        {children}
        <div>{footer}</div>
      </div>
    ) : null,
}));

import BankFeeds from './BankFeeds';

const oneAccount = {
  data: [
    { id: '1', name: 'Main', type: 'checking', balance: 100, institution: 'Bank', mask: '0001' },
  ],
  isLoading: false,
  isError: false,
};

describe('BankFeeds transaction states', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    canFinancePermissionMock.mockReturnValue(false);
    createBankAccountMock.mockReturnValue({ mutate: vi.fn(), isPending: false, reset: vi.fn() });
    bankAccountsMock.mockReturnValue(oneAccount);
  });

  it('claims no account count while the accounts are still loading', () => {
    bankAccountsMock.mockReturnValue({ data: undefined, isLoading: true, isError: false });
    bankTransactionsMock.mockReturnValue({ data: [], isLoading: false, isError: false });

    render(<BankFeeds />);

    expect(screen.queryByText(/financeBankAccounts.accountCount/)).not.toBeInTheDocument();
  });

  it('explains an empty account list instead of an empty grid', () => {
    bankAccountsMock.mockReturnValue({ data: [], isLoading: false, isError: false });
    bankTransactionsMock.mockReturnValue({ data: [], isLoading: false, isError: false });

    render(<BankFeeds />);

    expect(screen.getByText('financeBankAccounts.emptyTitle')).toBeInTheDocument();
    expect(screen.getByText('financeBankAccounts.emptyDescription')).toBeInTheDocument();
  });

  it('shows the list failure with an enabled Refresh button when settled', () => {
    const refetch = vi.fn();
    bankAccountsMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      isFetching: false,
      refetch,
    });
    bankTransactionsMock.mockReturnValue({ data: [], isLoading: false, isError: false });

    render(<BankFeeds />);

    expect(screen.getByRole('alert')).toHaveTextContent('financeBankAccounts.loadFailed');
    expect(screen.queryByText(/accountCount/)).not.toBeInTheDocument();
    const refreshButton = screen.getByRole('button', { name: 'financeCommon.refresh' });
    expect(refreshButton).toBeEnabled();
    fireEvent.click(refreshButton);
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('disables Refresh only while the retry fetch is in flight', () => {
    bankAccountsMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      isFetching: true,
      refetch: vi.fn(),
    });
    bankTransactionsMock.mockReturnValue({ data: [], isLoading: false, isError: false });

    render(<BankFeeds />);

    expect(screen.getByRole('button', { name: 'financeCommon.refresh' })).toBeDisabled();
  });

  it('renders an account whose optional fields were omitted with zero balance', () => {
    bankAccountsMock.mockReturnValue({
      data: [
        {
          id: '2',
          name: 'Operating Account',
          type: null,
          balance: 0,
          currency: 'USD',
          institution: null,
          mask: null,
        },
      ],
      isLoading: false,
      isError: false,
    });
    bankTransactionsMock.mockReturnValue({ data: [], isLoading: false, isError: false });

    render(<BankFeeds />);

    expect(screen.getByText('Operating Account')).toBeInTheDocument();
    expect(screen.getAllByText('0.00').length).toBeGreaterThan(0);
  });

  it('renders a retryable error instead of an empty transaction table', () => {
    const refetch = vi.fn();
    bankTransactionsMock.mockReturnValue({
      data: [],
      isLoading: false,
      isError: true,
      refetch,
    });

    render(<BankFeeds />);

    expect(screen.getByRole('alert')).toHaveTextContent('financeErrors.generic');
    expect(screen.queryByText('financeCommon.noData')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'financeCommon.refresh' })).toBeInTheDocument();
  });

  it('renders normalized bank-feed transactions returned by the hook', () => {
    bankTransactionsMock.mockReturnValue({
      data: [
        {
          id: 'tx-1',
          matched: true,
          description: 'Acme payment',
          date: '2026-09-20',
          category: null,
          amount: 12.5,
        },
      ],
      isLoading: false,
      isError: false,
      refetch: vi.fn(),
    });

    render(<BankFeeds />);

    expect(screen.getByText('Acme payment')).toBeInTheDocument();
    expect(screen.getByText('2026-09-20')).toBeInTheDocument();
    expect(screen.getByText('12.50')).toBeInTheDocument();
    expect(screen.getByText('Matched')).toBeInTheDocument();
  });

  it('shows each account and transaction in its own currency', () => {
    bankAccountsMock.mockReturnValue({
      ...oneAccount,
      data: [{ ...oneAccount.data[0], balance: 1.235, currency: 'KWD' }],
    });
    bankTransactionsMock.mockReturnValue({
      data: [
        {
          id: 'tx-1',
          matched: false,
          description: 'Euro transfer',
          date: '2026-09-20',
          category: null,
          amount: 40,
          currency: 'EUR',
        },
      ],
      isLoading: false,
      isError: false,
      refetch: vi.fn(),
    });

    render(<BankFeeds />);

    const balances = screen.getAllByText('1.24').map((el) => el.getAttribute('data-currency'));
    expect(balances).toContain('KWD');
    expect(screen.getByText('40.00')).toHaveAttribute('data-currency', 'EUR');
  });
});

describe('BankFeeds add account modal (T-1010)', () => {
  const mutate = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    canFinancePermissionMock.mockReturnValue(true);
    createBankAccountMock.mockReturnValue({ mutate, isPending: false, reset: vi.fn() });
    bankAccountsMock.mockReturnValue({ data: [], isLoading: false, isError: false });
    bankTransactionsMock.mockReturnValue({ data: [], isLoading: false, isError: false });
  });

  it('creates a cash account with opening balance 0 and no bank name or last 4 digits', () => {
    mutate.mockImplementation((_vars: unknown, opts?: { onSuccess?: () => void }) => {
      opts?.onSuccess?.();
    });

    render(<BankFeeds />);

    fireEvent.click(screen.getAllByRole('button', { name: /financeBankAccounts\.connect/ })[0]);
    fireEvent.change(screen.getByLabelText('financeBankAccounts.accountName'), {
      target: { value: 'Petty Cash' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.typeLabel'), {
      target: { value: 'cash' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.openingBalance'), {
      target: { value: '0' },
    });
    fireEvent.click(screen.getByRole('button', { name: /financeBankAccounts\.addAccountAction/ }));

    expect(mutate).toHaveBeenCalledWith(
      {
        name: 'Petty Cash',
        bankName: '',
        accountType: 'cash',
        lastFour: '',
        balance: 0,
        currency: 'USD',
      },
      expect.objectContaining({ onSuccess: expect.any(Function) })
    );
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('creates an account with a normal positive balance', () => {
    mutate.mockImplementation((_vars: unknown, opts?: { onSuccess?: () => void }) => {
      opts?.onSuccess?.();
    });

    render(<BankFeeds />);

    fireEvent.click(screen.getAllByRole('button', { name: /financeBankAccounts\.connect/ })[0]);
    fireEvent.change(screen.getByLabelText('financeBankAccounts.accountName'), {
      target: { value: 'Operating' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.bank'), {
      target: { value: 'Acme Bank' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.last4'), {
      target: { value: '4321' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.openingBalance'), {
      target: { value: '250.75' },
    });
    fireEvent.click(screen.getByRole('button', { name: /financeBankAccounts\.addAccountAction/ }));

    expect(mutate).toHaveBeenCalledWith(
      {
        name: 'Operating',
        bankName: 'Acme Bank',
        accountType: 'checking',
        lastFour: '4321',
        balance: 250.75,
        currency: 'USD',
      },
      expect.any(Object)
    );
  });

  it('shows a clear inline error in the dialog when validation or the server rejects submission', () => {
    mutate.mockImplementation((_vars: unknown, opts?: { onError?: (err: Error) => void }) => {
      opts?.onError?.(new Error('Server rejected account'));
    });

    render(<BankFeeds />);

    fireEvent.click(screen.getAllByRole('button', { name: /financeBankAccounts\.connect/ })[0]);
    fireEvent.click(screen.getByRole('button', { name: /financeBankAccounts\.addAccountAction/ }));
    expect(screen.getByRole('alert')).toHaveTextContent(
      'financeBankAccounts.validation.nameRequired'
    );
    expect(mutate).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText('financeBankAccounts.accountName'), {
      target: { value: 'Petty Cash' },
    });
    fireEvent.click(screen.getByRole('button', { name: /financeBankAccounts\.addAccountAction/ }));

    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('Server rejected account');
  });

  it('rejects partial last 4 digits or negative opening balance with an inline validation error', () => {
    render(<BankFeeds />);

    fireEvent.click(screen.getAllByRole('button', { name: /financeBankAccounts\.connect/ })[0]);
    fireEvent.change(screen.getByLabelText('financeBankAccounts.accountName'), {
      target: { value: 'Drawer' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.last4'), {
      target: { value: '12' },
    });
    fireEvent.click(screen.getByRole('button', { name: /financeBankAccounts\.addAccountAction/ }));
    expect(screen.getByRole('alert')).toHaveTextContent(
      'financeBankAccounts.validation.last4Invalid'
    );
    expect(mutate).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText('financeBankAccounts.last4'), {
      target: { value: '' },
    });
    fireEvent.change(screen.getByLabelText('financeBankAccounts.openingBalance'), {
      target: { value: '-5' },
    });
    fireEvent.click(screen.getByRole('button', { name: /financeBankAccounts\.addAccountAction/ }));
    expect(screen.getByRole('alert')).toHaveTextContent(
      'financeBankAccounts.validation.balanceInvalid'
    );
    expect(mutate).not.toHaveBeenCalled();
  });
});
