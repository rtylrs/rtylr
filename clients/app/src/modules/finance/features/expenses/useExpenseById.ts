import { createOneKitClient, toFiniteNumber } from '@voxire/api';
import { useQuery } from '@tanstack/react-query';
import { ExpensesServiceClient } from '@voxire/voxie/finance/expenses/v1/client';
import type {
  Expense as ApiExpense,
  RegisterExpenseDetails as ApiRegisterDetails,
} from '@voxire/voxie/finance/expenses/v1/types';
import type { Expense } from '../../shared/services/financeApi';

const expensesClient = createOneKitClient(ExpensesServiceClient, 'finance');

/** What a manager needs to review an expense a cashier paid at the till. */
export interface RegisterDetails {
  cashierName: string;
  locationName: string;
  /** The business's currency, which the expense is valued in. */
  baseCurrency: string;
  /** The expense has no value yet, so it is corrected and not confirmed. */
  needsRate: boolean;
  reviewedByName: string;
  reviewedAt: string | null;
  reviewReason: string;
}

export interface ExpenseDetail extends Expense {
  paymentMethod?: string | null;
  isTaxDeductible?: boolean | null;
  taxAmount?: number | null;
  /** Set on an expense from the till only. */
  register?: RegisterDetails;
}

function mapRegister(details: ApiRegisterDetails | undefined): RegisterDetails | undefined {
  if (!details) return undefined;
  return {
    cashierName: details.cashierName ?? '',
    locationName: details.locationName ?? '',
    baseCurrency: details.baseCurrency ?? '',
    needsRate: details.needsRate ?? false,
    reviewedByName: details.reviewedByName ?? '',
    reviewedAt: details.reviewedAt ?? null,
    reviewReason: details.reviewReason ?? '',
  };
}

function toNullableNumber(value: unknown): number | null {
  if (value === null || value === undefined || value === '') return null;
  return toFiniteNumber(value);
}

export function mapExpense(expense: ApiExpense | undefined): ExpenseDetail | undefined {
  if (!expense) return undefined;

  return {
    id: expense.id ?? '',
    ownerId: toNullableNumber(expense.ownerId),
    categoryId: toNullableNumber(expense.categoryId),
    description: expense.description ?? '',
    amount: toFiniteNumber(expense.amount),
    currency: expense.currency,
    vendor: expense.vendor,
    supplierId: expense.supplierId ?? null,
    supplierName: expense.supplierName ?? null,
    receiptUrl: expense.receiptUrl,
    paymentMethod: expense.paymentMethod ?? null,
    isTaxDeductible: expense.isTaxDeductible ?? null,
    taxAmount: toNullableNumber(expense.taxAmount),
    notes: expense.notes ?? null,
    expenseDate: expense.expenseDate ?? '',
    status: expense.status ?? '',
    reference: expense.reference ?? null,
    sourceType: expense.sourceType ?? null,
    reviewStatus: expense.reviewStatus ?? null,
    reviewVersion: expense.reviewVersion ?? 0,
    originalAmount: expense.originalAmount != null ? toFiniteNumber(expense.originalAmount) : null,
    originalCurrency: expense.originalCurrency ?? null,
    exchangeRate: expense.exchangeRate ?? null,
    createdAt: expense.createdAt,
    updatedAt: expense.updatedAt,
  };
}

export function useExpenseById(id: string | undefined) {
  return useQuery<ExpenseDetail>({
    queryKey: ['finance', 'expense', id],
    queryFn: async (): Promise<ExpenseDetail> => {
      const res = await expensesClient.getExpense({ id: id ?? '' });
      const expense = mapExpense(res.expense);
      if (!expense) throw new Error('Expense not found');
      return { ...expense, register: mapRegister(res.register) };
    },
    enabled: !!id,
  });
}
