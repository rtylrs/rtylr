import { createOneKitClient } from '@voxire/api';
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { CategoryServiceClient } from '@voxire/voxie/erp/category/v1/client';
import type {
  Category,
  CreateCategoryRequest,
  CreateCategoryResponse,
  DeleteCategoryResponse,
  ReorderCategoriesResponse,
  UpdateCategoryRequest,
  UpdateCategoryResponse,
} from '@voxire/voxie/erp/category/v1/types';
import { ERP_LIST_LIMIT } from '../../shared/lib/erpListBounds';

const categoryClient = createOneKitClient(CategoryServiceClient, 'erp');

export type { Category };

export async function fetchAllCategories(): Promise<Category[]> {
  const categories: Category[] = [];
  let offset = 0;

  while (true) {
    const response = await categoryClient.listCategories({ limit: ERP_LIST_LIMIT, offset });
    const page = response.categories ?? [];
    categories.push(...page);

    const hasMore =
      response.hasMore ??
      (response.total !== undefined
        ? categories.length < response.total
        : page.length === ERP_LIST_LIMIT);
    if (!hasMore || page.length === 0) return categories;
    offset += page.length;
  }
}

export function useCategories() {
  return useQuery<Category[]>({
    queryKey: ['categories'],
    queryFn: fetchAllCategories,
  });
}

/**
 * The menu and the product screens show each item's category name, so a
 * rename or a delete refreshes them as well as the category list.
 */
function refreshCategoryReaders(qc: QueryClient) {
  for (const queryKey of [
    ['categories'],
    ['menus'],
    ['menu'],
    ['menu-builder', 'catalog-items'],
    ['products'],
    ['product'],
    ['product-full'],
  ]) {
    void qc.invalidateQueries({ queryKey });
  }
}

export function useCreateCategory() {
  const qc = useQueryClient();
  return useMutation<CreateCategoryResponse, Error, CreateCategoryRequest>({
    mutationFn: (data) => categoryClient.createCategory(data),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['categories'] }),
  });
}

export function useDeleteCategory() {
  const qc = useQueryClient();
  return useMutation<DeleteCategoryResponse, Error, string>({
    mutationFn: (id) => categoryClient.deleteCategory({ id }),
    onSuccess: () => refreshCategoryReaders(qc),
  });
}

/**
 * Sends the business's categories in their new order. The list shows the new
 * order at once and goes back if the server refuses it.
 */
export function useReorderCategories() {
  const qc = useQueryClient();
  return useMutation<ReorderCategoriesResponse, Error, Category[], { previous?: Category[] }>({
    mutationFn: (ordered) =>
      categoryClient.reorderCategories({
        body: { categoryIds: ordered.map((category) => category.id ?? '') },
      }),
    onMutate: async (ordered) => {
      await qc.cancelQueries({ queryKey: ['categories'] });
      const previous = qc.getQueryData<Category[]>(['categories']);
      qc.setQueryData<Category[]>(['categories'], ordered);
      return { previous };
    },
    onError: (_error, _ordered, context) => {
      if (context?.previous) qc.setQueryData(['categories'], context.previous);
    },
    onSettled: () => refreshCategoryReaders(qc),
  });
}

export function useUpdateCategory() {
  const qc = useQueryClient();
  return useMutation<UpdateCategoryResponse, Error, UpdateCategoryRequest>({
    mutationFn: (data) => categoryClient.updateCategory(data),
    onSuccess: () => refreshCategoryReaders(qc),
  });
}
