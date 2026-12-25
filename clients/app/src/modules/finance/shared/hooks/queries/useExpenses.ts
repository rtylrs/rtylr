import { createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { useMutation, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { ExpensesServiceClient } from '@voxire/voxie/finance/expenses/v1/client';

const expensesClient = createOneKitClient(ExpensesServiceClient, 'finance');

/** The message for each code the API sends when it refuses to change an expense. */
const REVIEW_REFUSALS: Record<string, string> = {
  expense_not_valued: 'financeExpenses.reviewRefused.notValued',
  register_expense_not_rejectable: 'financeExpenses.reviewRefused.fromRegister',
  register_expense_needs_review: 'financeExpenses.reviewRefused.needsReview',
  register_expense_not_deletable: 'financeExpenses.reviewRefused.notDeletable',
  expense_review_stale: 'financeExpenses.reviewRefused.stale',
  register_expense_rejected: 'financeExpenses.reviewRefused.rejected',
  register_expense_not_rejected: 'financeExpenses.reviewRefused.notRejected',
  register_expense_settled: 'financeExpenses.reviewRefused.settled',
  register_expense_written_off: 'financeExpenses.reviewRefused.writtenOff',
  register_expense_voided: 'financeExpenses.reviewRefused.voided',
  settle_account_invalid: 'financeExpenses.reviewRefused.accountInvalid',
  invalid_exchange_rate: 'financeExpenses.reviewRefused.invalidRate',
  exchange_rate_not_needed: 'financeExpenses.reviewRefused.rateNotNeeded',
  expense_category_not_found: 'financeExpenses.reviewRefused.categoryGone',
  expense_supplier_not_found: 'financeExpenses.reviewRefused.supplierGone',
  nothing_to_correct: 'financeExpenses.reviewRefused.nothingToCorrect',
};

function refusalCode(error: unknown): unknown {
  return (error as { code?: unknown } | null)?.code;
}

export function expenseErrorMessage(error: unknown, t: TFunction<'financeCommon'>): string {
  const code = refusalCode(error);
  const key = typeof code === 'string' ? REVIEW_REFUSALS[code] : undefined;
  return key ? t(key) : getOneKitErrorMessage(error, t('financeErrors.generic'));
}

/**
 * Refreshes everything an expense change can move: the lists, the P&L (which
 * counts approved expenses and reports pending ones) and the dashboard.
 */
export function invalidateExpenseQueries(queryClient: QueryClient): void {
  void queryClient.invalidateQueries({ queryKey: ['finance', 'expenses'] });
  void queryClient.invalidateQueries({ queryKey: ['finance', 'pl'] });
  void queryClient.invalidateQueries({ queryKey: ['finance', 'finance-dashboard'] });
}

export const useApproveExpense = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('financeCommon');

  return useMutation({
    mutationFn: (id: string): Promise<void> =>
      expensesClient
        .updateExpenseStatus({ id, body: { status: 'approved' } })
        .then(() => undefined),
    onSuccess: (_data, id) => {
      invalidateExpenseQueries(queryClient);
      queryClient.invalidateQueries({ queryKey: ['finance', 'expense', id] });
      toast.success(t('financeExpenses.approved'));
    },
    onError: (error) => {
      toast.error(expenseErrorMessage(error, t));
    },
  });
};

export const useRejectExpense = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('financeCommon');

  return useMutation({
    mutationFn: (id: string): Promise<void> =>
      expensesClient
        .updateExpenseStatus({ id, body: { status: 'rejected' } })
        .then(() => undefined),
    onSuccess: (_data, id) => {
      invalidateExpenseQueries(queryClient);
      queryClient.invalidateQueries({ queryKey: ['finance', 'expense', id] });
      toast.success(t('financeExpenses.rejected'));
    },
    onError: (error) => {
      toast.error(expenseErrorMessage(error, t));
    },
  });
};

/** Rejects a till expense, or ends a rejected one. */
export interface RegisterExpenseDecision {
  action: 'reject' | 'settle' | 'write_off';
  reason: string;
  /** Where the money of a settled expense went. Omitted, Cash. */
  accountId?: string;
  /** Values an expense that has no value yet as it is written off. */
  exchangeRate?: string;
}

const DECIDED: Record<RegisterExpenseDecision['action'], string> = {
  reject: 'financeExpenses.register.rejected',
  settle: 'financeExpenses.register.settled',
  write_off: 'financeExpenses.register.writtenOff',
};

/** A manager's review of an expense a cashier paid at the till. */
export interface RegisterExpenseReview {
  id: string;
  /** The version the manager saw, so a review made in between is not replaced. */
  version: number;
  decision?: RegisterExpenseDecision;
  /** Omitted with `decision` to confirm the expense as recorded. */
  correction?: {
    categoryId: number | null;
    description: string;
    vendor: string;
    reference: string;
    /** Omitted to keep the value as it is. */
    exchangeRate?: string;
    reason: string;
  };
}

export const useReviewRegisterExpense = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('financeCommon');

  return useMutation({
    mutationFn: ({ id, version, correction, decision }: RegisterExpenseReview): Promise<void> =>
      expensesClient
        .reviewRegisterExpense({
          id,
          body: decision
            ? { ...decision, reviewVersion: version }
            : correction
              ? {
                  action: 'correct',
                  reviewVersion: version,
                  ...correction,
                  categoryId:
                    correction.categoryId != null ? String(correction.categoryId) : undefined,
                }
              : { action: 'confirm', reviewVersion: version },
        })
        .then(() => undefined),
    onSuccess: (_data, { correction, decision }) => {
      toast.success(
        t(
          decision
            ? DECIDED[decision.action]
            : correction
              ? 'financeExpenses.register.corrected'
              : 'financeExpenses.register.confirmed'
        )
      );
    },
    onError: (error) => {
      toast.error(expenseErrorMessage(error, t));
    },
    // After a refusal too: the expense may no longer be the one on screen.
    onSettled: (_data, _error, { id }) => {
      invalidateExpenseQueries(queryClient);
      void queryClient.invalidateQueries({ queryKey: ['finance', 'expense', id] });
      // Rejecting, settling and writing off move money between accounts.
      void queryClient.invalidateQueries({ queryKey: ['finance', 'chart-of-accounts'] });
      void queryClient.invalidateQueries({ queryKey: ['finance', 'journal'] });
    },
  });
};
