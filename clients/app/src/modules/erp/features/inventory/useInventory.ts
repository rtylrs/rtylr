import { createOneKitClient } from '@voxire/api';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { InventoryServiceClient } from '@voxire/voxie/erp/inventory/v1/client';
import type {
  AdjustInventoryRequest,
  AdjustInventoryResponse,
  InventoryReportItem,
  StockLevel,
} from '@voxire/voxie/erp/inventory/v1/types';
import { ERP_LIST_LIMIT } from '../../shared/lib/erpListBounds';
import { invalidateStockDerivedQueries } from '../../shared/lib/stockInvalidation';
import { apiErrorMessage } from '../../shared/lib/apiErrorMessage';

const inventoryClient = createOneKitClient(InventoryServiceClient, 'erp');

export type { InventoryReportItem, StockLevel };

export type AdjustInventoryInput = AdjustInventoryRequest;

type InventoryPage<T> = {
  items?: T[];
  hasMore?: boolean;
  total?: number;
};

async function fetchAllPages<T>(fetchPage: (offset: number) => Promise<InventoryPage<T>>) {
  const items: T[] = [];
  let offset = 0;

  while (true) {
    const response = await fetchPage(offset);
    const page = response.items ?? [];
    items.push(...page);

    const hasMore =
      response.hasMore ??
      (response.total !== undefined
        ? items.length < response.total
        : page.length === ERP_LIST_LIMIT);
    if (!hasMore || page.length === 0) return items;
    offset += page.length;
  }
}

export function fetchAllInventoryReport(): Promise<InventoryReportItem[]> {
  return fetchAllPages((offset) =>
    inventoryClient.getInventoryReport({ limit: ERP_LIST_LIMIT, offset })
  );
}

export function fetchAllLowStock(): Promise<InventoryReportItem[]> {
  return fetchAllPages((offset) => inventoryClient.getLowStock({ limit: ERP_LIST_LIMIT, offset }));
}

export function useInventoryReport() {
  return useQuery<InventoryReportItem[]>({
    queryKey: ['inventory-report'],
    queryFn: fetchAllInventoryReport,
  });
}

export function useLowStock() {
  return useQuery<InventoryReportItem[]>({
    queryKey: ['low-stock'],
    queryFn: fetchAllLowStock,
  });
}

export function useAdjustInventory() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  return useMutation<AdjustInventoryResponse, Error, AdjustInventoryInput>({
    mutationFn: (data) => inventoryClient.adjustInventory(data),
    onSuccess: () => {
      invalidateStockDerivedQueries(qc);
    },
    onError: (error) => toast.error(apiErrorMessage(error, t('erp.inventory.adjustFailed'))),
  });
}

// The levels endpoint takes at most this many product ids per request.
const STOCK_LEVEL_BATCH = 100;

export async function fetchStockLevels(productIds: string[]): Promise<Map<string, StockLevel[]>> {
  const unique = [...new Set(productIds.filter(Boolean))];
  const batches: string[][] = [];
  for (let i = 0; i < unique.length; i += STOCK_LEVEL_BATCH) {
    batches.push(unique.slice(i, i + STOCK_LEVEL_BATCH));
  }
  const responses = await Promise.all(
    batches.map((ids) => inventoryClient.listStockLevels({ productIds: ids.join(',') }))
  );
  const byProduct = new Map<string, StockLevel[]>();
  for (const level of responses.flatMap((response) => response.items ?? [])) {
    const productId = level.productId ?? '';
    byProduct.set(productId, [...(byProduct.get(productId) ?? []), level]);
  }
  return byProduct;
}

/** Stock per location for the given products, keyed by product id. */
export function useStockLevels(productIds: string[]) {
  const key = [...new Set(productIds.filter(Boolean))].sort();
  return useQuery<Map<string, StockLevel[]>>({
    queryKey: ['stock-levels', key],
    queryFn: () => fetchStockLevels(key),
    enabled: key.length > 0,
  });
}

/** Quantity held outside any warehouse, which a stock take cannot count. */
export function unassignedQuantity(levels: StockLevel[] | undefined): number {
  return (levels ?? [])
    .filter((level) => level.locationKind === 'unassigned')
    .reduce((sum, level) => sum + (level.onHand ?? 0), 0);
}
