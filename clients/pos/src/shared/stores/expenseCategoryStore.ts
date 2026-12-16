import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createOneKitClient } from '@voxire/api';
import { ExpenseCategoryServiceClient } from '@voxire/voxie/pos/expense_category/v1/client';
import { operatorTokenHeader } from '../services/api/operatorToken';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

/** A Finance expense category, as the Register offers it. */
export interface ExpenseCategory {
  id: string;
  name: string;
}

interface ExpenseCategoryState {
  /** The business's categories by name, as the server last gave them. */
  categories: ExpenseCategory[];
}

interface ExpenseCategoryActions {
  /** Reads every category. Offline, the last ones stay. */
  refresh: (locationId: number) => Promise<void>;
}

/** The most the server returns in one page. */
const PAGE_SIZE = 200;

const categoryClient = createOneKitClient(ExpenseCategoryServiceClient, 'pos');

export const useExpenseCategoryStore = create<ExpenseCategoryState & ExpenseCategoryActions>()(
  persist(
    (set) => ({
      categories: [],
      refresh: async (locationId) => {
        const headers = operatorTokenHeader();
        const categories: ExpenseCategory[] = [];
        for (let page = 1, more = true; more; page += 1) {
          const response = await categoryClient.listRegisterExpenseCategories(
            { locationId: String(locationId), page, pageSize: PAGE_SIZE },
            { headers }
          );
          const rows = response.categories ?? [];
          for (const { id, name } of rows) if (id && name) categories.push({ id, name });
          more = response.hasMore === true && rows.length > 0;
        }
        set({ categories });
      },
    }),
    {
      name: 'pos-expense-categories',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: (state) => ({ categories: state.categories }),
    }
  )
);
