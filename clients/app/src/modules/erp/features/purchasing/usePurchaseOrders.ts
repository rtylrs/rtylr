import { createOneKitClient } from '@voxire/api';
import { QueryClient, useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { ApiError, PurchaseOrderServiceClient } from '@voxire/voxie/erp/purchase_order/v1/client';
import type {
  ApprovePurchaseOrderResponse,
  CreatePurchaseOrderRequest,
  CreatePurchaseOrderResponse,
  GetPurchaseOrderHistoryResponse,
  GetPurchaseOrderResponse,
  ListPurchaseOrdersResponse,
  PurchaseOrder,
  ReplacePurchaseOrderItemsRequest,
  ReplacePurchaseOrderItemsResponse,
  UpdatePurchaseOrderStatusRequest,
  UpdatePurchaseOrderStatusResponse,
} from '@voxire/voxie/erp/purchase_order/v1/types';
import { invalidateStockDerivedQueries } from '../../shared/lib/stockInvalidation';
import { displayPurchaseOrderStatus, purchaseOrderLabel } from './purchaseOrderStatusUtils';

const purchaseOrderClient = createOneKitClient(PurchaseOrderServiceClient, 'erp');

export type { CreatePurchaseOrderRequest, GetPurchaseOrderResponse, PurchaseOrder };

export interface UsePurchaseOrdersParams {
  page?: number;
  pageSize?: number;
  status?: string;
}

const EXPORT_PAGE_SIZE = 100;

export async function fetchAllPurchaseOrders(
  params: Pick<UsePurchaseOrdersParams, 'status'> = {}
): Promise<PurchaseOrder[]> {
  const purchaseOrders: PurchaseOrder[] = [];
  let page = 1;

  while (true) {
    const response = await purchaseOrderClient.listPurchaseOrders({
      status: params.status ?? '',
      page,
      pageSize: EXPORT_PAGE_SIZE,
    });
    const pageOrders = response.purchaseOrders ?? [];
    purchaseOrders.push(...pageOrders);

    const hasMore = response.hasMore ?? pageOrders.length === EXPORT_PAGE_SIZE;
    if (!hasMore || pageOrders.length === 0) return purchaseOrders;
    page += 1;
  }
}

export async function fetchPurchaseOrderExport(
  status: string | undefined,
  supplierName: (id: string | undefined) => string,
  unavailable: string
) {
  const orders = await fetchAllPurchaseOrders({ status });
  const rows = [];
  const batchSize = 5;
  for (let i = 0; i < orders.length; i += batchSize) {
    const batch = await Promise.all(
      orders.slice(i, i + batchSize).map(async ({ id }) => {
        if (!id) throw new Error(unavailable);
        const { purchaseOrder: order, destinationLocationName } =
          await purchaseOrderClient.getPurchaseOrder({ id });
        if (!order) throw new Error(unavailable);
        return {
          id,
          poNumber: purchaseOrderLabel(order),
          supplier: supplierName(order.supplierId),
          createdAt: order.createdAt,
          expectedDelivery: order.expectedDelivery ?? '',
          deliveryLocation: destinationLocationName ?? '',
          items: order.items?.length ?? 0,
          total: order.total,
          currency: order.currency ?? '',
          status: displayPurchaseOrderStatus(order.status ?? ''),
        };
      })
    );
    rows.push(...batch);
  }
  return rows;
}

export function usePurchaseOrders(params: UsePurchaseOrdersParams = {}) {
  const { page = 1, pageSize = 50, status = '' } = params;
  return useQuery<ListPurchaseOrdersResponse>({
    queryKey: ['purchase-orders', { page, pageSize, status }],
    queryFn: () => purchaseOrderClient.listPurchaseOrders({ page, pageSize, status }),
  });
}

/** True when the server says the order does not exist in this business. */
export function isPurchaseOrderNotFound(error: unknown): boolean {
  return error instanceof ApiError && error.statusCode === 404;
}

function purchaseOrderDetailQuery(id: string | undefined) {
  return {
    queryKey: ['purchase-orders', 'detail', id],
    enabled: !!id,
    queryFn: () => purchaseOrderClient.getPurchaseOrder({ id: id ?? '' }),
    retry: (failures: number, error: Error) => !isPurchaseOrderNotFound(error) && failures < 2,
  };
}

/**
 * Detail fetch for one purchase order. The list response carries no line
 * items, so screens that need the lines (Receiving) must load the order
 * through getPurchaseOrder.
 *
 * `fresh` is for Receiving, which counts from the order: a copy cached by the order
 * page can predate a delivery, and the server refuses to lower what was received.
 * Other callers, such as the list rows, keep the app's cache.
 */
export function usePurchaseOrder(id: string | undefined, options: { fresh?: boolean } = {}) {
  return useQuery<GetPurchaseOrderResponse, Error, PurchaseOrder | null>({
    ...purchaseOrderDetailQuery(id),
    ...(options.fresh ? { staleTime: 0 } : {}),
    select: (response) => response.purchaseOrder ?? null,
  });
}

/** The order with its creator and delivery location names, for the detail page. */
export function usePurchaseOrderDetail(id: string | undefined) {
  return useQuery<GetPurchaseOrderResponse, Error>(purchaseOrderDetailQuery(id));
}

/** Who created, sent, approved and received the order, oldest first. */
export function usePurchaseOrderHistory(id: string | undefined) {
  return useQuery<GetPurchaseOrderHistoryResponse, Error>({
    queryKey: ['purchase-orders', 'history', id],
    enabled: !!id,
    queryFn: () => purchaseOrderClient.getPurchaseOrderHistory({ id: id ?? '' }),
    // Always fresh when the page opens: a change made elsewhere reaches the history later.
    staleTime: 0,
    retry: (failures, error) => !isPurchaseOrderNotFound(error) && failures < 2,
  });
}

export function useAllPurchaseOrders() {
  return useQuery<PurchaseOrder[]>({
    queryKey: ['purchase-orders', 'all'],
    queryFn: () => fetchAllPurchaseOrders(),
  });
}

// The history comes from a log the worker fills a moment after the change, so it is
// fetched again once that has had time to happen.
/**
 * The worker copies a change into the history on a schedule that runs once a minute by
 * default, so the history is fetched again a few times across that window, not once.
 */
export const HISTORY_REFRESH_DELAYS_MS = [3_000, 20_000, 45_000, 75_000];

export function refreshHistoryLater(qc: QueryClient) {
  for (const delay of HISTORY_REFRESH_DELAYS_MS) {
    setTimeout(
      () => void qc.invalidateQueries({ queryKey: ['purchase-orders', 'history'] }),
      delay
    );
  }
}

// Mutations leave error reporting to the screen that triggered them, which
// knows the context; a hook-level toast on top of that showed every failure
// twice.
export function useCreatePurchaseOrder() {
  const qc = useQueryClient();
  return useMutation<CreatePurchaseOrderResponse, Error, CreatePurchaseOrderRequest>({
    mutationFn: (data) => purchaseOrderClient.createPurchaseOrder(data),
    onSuccess: () => {
      refreshHistoryLater(qc);
      return qc.invalidateQueries({ queryKey: ['purchase-orders'] });
    },
  });
}

export function useUpdatePurchaseOrderStatus() {
  const qc = useQueryClient();
  return useMutation<UpdatePurchaseOrderStatusResponse, Error, UpdatePurchaseOrderStatusRequest>({
    mutationFn: (data) => purchaseOrderClient.updatePurchaseOrderStatus(data),
    onSuccess: (_response, request) => {
      void qc.invalidateQueries({ queryKey: ['purchase-orders'] });
      refreshHistoryLater(qc);
      // Receiving adds stock, so every stock-derived view is stale.
      if (request.body?.status === 'received') invalidateStockDerivedQueries(qc);
    },
  });
}

export function useApprovePurchaseOrder() {
  const qc = useQueryClient();
  return useMutation<ApprovePurchaseOrderResponse, Error, string>({
    mutationFn: (id) => purchaseOrderClient.approvePurchaseOrder({ id }),
    onSuccess: () => {
      refreshHistoryLater(qc);
      return qc.invalidateQueries({ queryKey: ['purchase-orders'] });
    },
  });
}

/** Replaces the lines of a draft order. */
export function useReplacePurchaseOrderItems() {
  const qc = useQueryClient();
  return useMutation<ReplacePurchaseOrderItemsResponse, Error, ReplacePurchaseOrderItemsRequest>({
    mutationFn: (data) => purchaseOrderClient.replacePurchaseOrderItems(data),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['purchase-orders'] }),
  });
}
