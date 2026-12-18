import { createOneKitClient, getOneKitErrorMessage, unwrap } from '@voxire/api';
import { z } from 'zod';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { financeApi } from '../services/financeApi';
import { BankAccountServiceClient } from '@voxire/voxie/finance/bank_account/v1/client';
import type { BankAccount } from '@voxire/voxie/finance/bank_account/v1/types';
import { bankAccountSchema, bankTransactionSchema } from '../schemas/accounts';

const bankAccountClient = createOneKitClient(BankAccountServiceClient, 'finance');

function bankAccountRows(payload: unknown): BankAccount[] {
  if (Array.isArray(payload)) return payload as BankAccount[];
  if (payload && typeof payload === 'object') {
    const record = payload as { accounts?: unknown; pagination?: unknown };
    if (Array.isArray(record.accounts)) {
      return record.accounts as BankAccount[];
    }
    // OneKit's Go JSON serializer omits empty repeated slices, so an empty page
    // arrives as `{ pagination: { page, limit } }` without an `accounts` key.
    if (
      record.accounts === undefined &&
      record.pagination !== null &&
      typeof record.pagination === 'object' &&
      !Array.isArray(record.pagination)
    ) {
      return [];
    }
  }
  throw new TypeError('Expected a list response with "accounts"');
}

export function useBankAccounts() {
  return useQuery({
    queryKey: ['finance', 'bank-accounts'],
    queryFn: async () => {
      // Unset sort fields are left out rather than sent empty; the server
      // sorts by name by default.
      const res = await bankAccountClient.listBankAccounts({ page: 1, limit: 100 });
      return z.array(bankAccountSchema).parse(
        bankAccountRows(res).map((a) => ({
          id: a.id,
          name: a.name ?? '',
          type: a.accountType ?? null,
          // Go omits zero balances on the wire; treat omitted balance as 0.
          balance: a.balance ?? 0,
          currency: a.currency ?? null,
          institution: a.bankName ?? null,
          mask: a.lastFour ?? null,
        }))
      );
    },
  });
}

export function useCreateBankAccount() {
  const queryClient = useQueryClient();
  const { t } = useTranslation('financeCommon');

  return useMutation({
    mutationFn: (data: {
      name: string;
      bankName?: string;
      accountType: string;
      lastFour?: string;
      balance: number;
      currency: string;
    }) =>
      bankAccountClient.createBankAccount({
        name: data.name,
        bankName: data.bankName || undefined,
        accountType: data.accountType,
        lastFour: data.lastFour || undefined,
        balance: data.balance,
        currency: data.currency,
        isPrimary: false,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['finance', 'bank-accounts'] });
      toast.success(t('financeBankAccounts.created'));
    },
    onError: (error) => {
      toast.error(getOneKitErrorMessage(error, t('financeErrors.generic')));
    },
  });
}

function bankTransactionRows(payload: unknown): unknown[] {
  if (Array.isArray(payload)) return payload;
  if (payload && typeof payload === 'object') {
    const transactions = (payload as { transactions?: unknown }).transactions;
    if (Array.isArray(transactions)) return transactions;
  }
  throw new Error('Invalid bank feed response');
}

// The literal /finance/bank-feeds endpoint is not part of the generated
// BankAccountService contract, but it does have a live response contract. Map
// and validate that response here so failures reach React Query instead of
// being converted into a successful empty list.
export function useBankTransactions(accountId?: string) {
  return useQuery({
    queryKey: ['finance', 'bank-tx', accountId ?? 'all'],
    queryFn: async () => {
      const res = await unwrap(financeApi.getBankFeeds(accountId));
      return z.array(bankTransactionSchema).parse(bankTransactionRows(res));
    },
  });
}
