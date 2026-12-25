import { createOneKitClient, toFiniteNumber } from '@voxire/api';
import { useQuery } from '@tanstack/react-query';
import { ExpensesServiceClient } from '@voxire/voxie/finance/expenses/v1/client';

// Finance is a foreign domain: read-only lookup so the ERP supplier page can
// show what was paid to the supplier. Client app id stays 'erp'.
const expensesClient = createOneKitClient(ExpensesServiceClient, 'erp');

export interface SupplierExpense {
  id: string;
  description: string;
  status: string;
  amount: number;
  currency: string;
  expenseDate: string;
}

/** Expenses read per supplier: the newest page only, so a full page may not be all of them. */
export const SUPPLIER_EXPENSES_PAGE_SIZE = 50;

export const SUPPLIER_EXPENSES_KEY = (supplierId: string) =>
  ['finance', 'expenses', 'by-supplier', supplierId] as const;

/**
 * The latest expenses paid to one supplier, served off
 * finance.expenses.v1.listExpenses with the supplier_id filter.
 *
 * Degrade: a member without Finance, or a failed read, yields null and the
 * panel leaves expenses out; never a claim that nothing was paid.
 * `enabled` lets the panel wait until it is opened.
 */
export function useSupplierExpenses(supplierId: string | undefined, enabled = true) {
  return useQuery<SupplierExpense[] | null>({
    queryKey: SUPPLIER_EXPENSES_KEY(supplierId ?? ''),
    queryFn: async (): Promise<SupplierExpense[] | null> => {
      if (!supplierId) return null;
      try {
        const res = await expensesClient.listExpenses({
          supplierId,
          page: 1,
          pageSize: SUPPLIER_EXPENSES_PAGE_SIZE,
        });
        return (res.expenses ?? []).map((e) => ({
          id: e.id ?? '',
          description: e.description ?? '',
          // A rejected till expense ends settled or written off.
          status:
            e.reviewStatus === 'settled' || e.reviewStatus === 'written_off'
              ? e.reviewStatus
              : (e.status ?? ''),
          amount: toFiniteNumber(e.amount),
          currency: e.currency ?? '',
          expenseDate: e.expenseDate ?? '',
        }));
      } catch {
        return null;
      }
    },
    enabled: !!supplierId && enabled,
    staleTime: 5 * 60 * 1000,
    retry: false,
  });
}
