// @vitest-environment happy-dom
import React from 'react';
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const {
  getBankFeedsMock,
  listBankAccountsMock,
  createBankAccountMock,
  toastSuccessMock,
  toastErrorMock,
} = vi.hoisted(() => ({
  getBankFeedsMock: vi.fn(),
  listBankAccountsMock: vi.fn(),
  createBankAccountMock: vi.fn(),
  toastSuccessMock: vi.fn(),
  toastErrorMock: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    listBankAccounts: listBankAccountsMock,
    createBankAccount: createBankAccountMock,
  }),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
  unwrap: async (value: unknown) => value,
}));

vi.mock('@voxire/voxie/finance/bank_account/v1/client', () => ({
  BankAccountServiceClient: class {},
}));

vi.mock('../services/financeApi', () => ({
  financeApi: { getBankFeeds: getBankFeedsMock },
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('sonner', () => ({
  toast: { error: toastErrorMock, success: toastSuccessMock },
}));

import { useBankAccounts, useBankTransactions, useCreateBankAccount } from './useBankAccounts';
import { validateCreateBankAccountRequest } from '@voxire/voxie/finance/bank_account/v1/types';

const createWrapper = () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return ({ children }: { children: React.ReactNode }) =>
    React.createElement(QueryClientProvider, { client }, children);
};

describe('useBankAccounts', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('treats a paginated response with omitted accounts as an empty list', async () => {
    listBankAccountsMock.mockResolvedValue({
      pagination: { page: 1, limit: 100 },
    });

    const { result } = renderHook(() => useBankAccounts(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual([]);
  });

  it('normalizes omitted zero-value fields from the Go wire response', async () => {
    listBankAccountsMock.mockResolvedValue({
      accounts: [{ id: '4', name: 'Operating Account', currency: 'USD' }],
      pagination: { page: 1, limit: 100, total: 1, totalPages: 1 },
    });

    const { result } = renderHook(() => useBankAccounts(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual([
      {
        id: '4',
        name: 'Operating Account',
        type: null,
        balance: 0,
        currency: 'USD',
        institution: null,
        mask: null,
      },
    ]);
  });

  it('maps a populated bank account list response', async () => {
    listBankAccountsMock.mockResolvedValue({
      accounts: [
        {
          id: '9',
          name: 'Main Checking',
          bankName: 'Cedar Bank',
          accountType: 'checking',
          lastFour: '4321',
          balance: 1525.5,
          currency: 'USD',
        },
      ],
      pagination: { page: 1, limit: 100, total: 1, totalPages: 1 },
    });

    const { result } = renderHook(() => useBankAccounts(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual([
      {
        id: '9',
        name: 'Main Checking',
        type: 'checking',
        balance: 1525.5,
        currency: 'USD',
        institution: 'Cedar Bank',
        mask: '4321',
      },
    ]);
  });

  it('still rejects empty or malformed objects that are not a paginated list', async () => {
    listBankAccountsMock.mockResolvedValue({});

    const { result } = renderHook(() => useBankAccounts(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));

    expect(result.current.data).toBeUndefined();
  });

  it('exposes transport failures as query errors', async () => {
    listBankAccountsMock.mockRejectedValue(new Error('500 internal error'));

    const { result } = renderHook(() => useBankAccounts(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));

    expect(result.current.data).toBeUndefined();
  });
});

describe('useBankTransactions', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('maps the real bank-feed wire row instead of treating it as invalid', async () => {
    getBankFeedsMock.mockResolvedValue({
      transactions: [
        {
          id: 7,
          ownerId: 12,
          bankAccountId: 3,
          amountMinorUnits: -1234,
          currency: 'USD',
          occurredAt: '2026-09-20T12:30:00Z',
          description: 'Coffee shop',
          externalId: 'ext-7',
          matchedExpenseId: null,
          matchedInvoiceId: 99,
          createdAt: '2026-09-20T12:31:00Z',
        },
      ],
    });

    const { result } = renderHook(() => useBankTransactions('account-3'), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));

    expect(result.current.data).toEqual([
      expect.objectContaining({
        id: '7',
        matched: true,
        amount: -12.34,
        date: '2026-09-20T12:30:00Z',
        description: 'Coffee shop',
      }),
    ]);
  });

  it('exposes transport failures as query errors rather than an empty success', async () => {
    getBankFeedsMock.mockRejectedValue(new Error('feed unavailable'));

    const { result } = renderHook(() => useBankTransactions(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));

    expect(result.current.data).toBeUndefined();
  });

  it('rejects a response without a transactions array', async () => {
    getBankFeedsMock.mockResolvedValue({ total: 0 });

    const { result } = renderHook(() => useBankTransactions(), { wrapper: createWrapper() });
    await waitFor(() => expect(result.current.isError).toBe(true));

    expect(result.current.data).toBeUndefined();
  });
});

describe('useCreateBankAccount', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('creates a cash account with opening balance 0 and omitted optional fields and invalidates the list', async () => {
    createBankAccountMock.mockResolvedValue({
      account: { id: '12', name: 'Petty Cash', accountType: 'cash', balance: 0, currency: 'USD' },
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const invalidateSpy = vi.spyOn(queryClient, 'invalidateQueries');
    const wrapper = ({ children }: { children: React.ReactNode }) =>
      React.createElement(QueryClientProvider, { client: queryClient }, children);

    const { result } = renderHook(() => useCreateBankAccount(), { wrapper });
    await result.current.mutateAsync({
      name: 'Petty Cash',
      bankName: '',
      accountType: 'cash',
      lastFour: '',
      balance: 0,
      currency: 'USD',
    });

    expect(createBankAccountMock).toHaveBeenCalledWith({
      name: 'Petty Cash',
      bankName: undefined,
      accountType: 'cash',
      lastFour: undefined,
      balance: 0,
      currency: 'USD',
      isPrimary: false,
    });
    expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: ['finance', 'bank-accounts'] });
    expect(toastSuccessMock).toHaveBeenCalledWith('financeBankAccounts.created');
  });

  it('generated request validator accepts a cash account with balance 0 and no bank name or last four', () => {
    expect(
      validateCreateBankAccountRequest({
        name: 'Petty Cash',
        accountType: 'cash',
        balance: 0,
        currency: 'USD',
      })
    ).toEqual([]);
    expect(
      validateCreateBankAccountRequest({
        name: 'Operating',
        bankName: 'Acme Bank',
        accountType: 'checking',
        lastFour: '4321',
        balance: 250.75,
        currency: 'USD',
      })
    ).toEqual([]);
    expect(
      validateCreateBankAccountRequest({
        name: 'Negative',
        accountType: 'cash',
        balance: -1,
        currency: 'USD',
      })
    ).toContain('balance violates @gte');
  });
});
