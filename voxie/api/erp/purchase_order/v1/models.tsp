import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace erp.purchase_order.v1;

model PurchaseOrderItem {
  @encode(string)
  id: int64;

  @encode(string)
  purchase_order_id: int64;

  @encode(string)
  product_id: int64;

  quantity_ordered: float64;
  quantity_received: float64;
  unit_cost: float64;
  total_cost: float64;
}

model PurchaseOrder {
  @encode(string)
  id: int64;

  @encode(string)
  owner_id: int64;

  @encode(string)
  supplier_id: int64;

  po_number: string;

  /** Currency of all line prices and totals. Older orders use the business currency. */
  currency?: string;

  /** Current lifecycle state. */
  status: string;

  subtotal: float64;
  tax_amount: float64;
  total: float64;
  expected_delivery?: string;
  received_at?: string;
  notes: string;

  @encode(string)
  created_by: int64;

  /** When the record was created. */
  created_at: string;

  /** When the record was last updated. */
  updated_at: string;

  items: PurchaseOrderItem[];
}

model CreatePurchaseOrderItemRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  product_id?: int64;

  @minValue(0)
  quantity_ordered: float64;

  @minValue(0)
  unit_cost: float64;
}

model ListPurchaseOrdersRequest {
  /** Filters purchase orders by lifecycle state. */
  @query("status")
  status: string;

  /** The 1-based page number. */
  @query("page")
  page: int32;

  /** The number of rows to return. */
  @query("page_size")
  page_size: int32;
}

model ListPurchaseOrdersResponse {
  purchase_orders: PurchaseOrder[];

  /** True when another page is available. */
  has_more: boolean;

  /** The returned 1-based page number. */
  page: int32;

  /** The returned page size. */
  page_size: int32;
}

model CreatePurchaseOrderRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  supplier_id?: int64;

  @Onkt.required
  po_number: string;

  /** Accepted business currency. Omission preserves legacy base-currency orders. */
  currency?: string;

  @minValue(0)
  tax_amount: float64;

  @Onkt.required
  expected_delivery: string;

  notes: string;

  @minItems(1)
  @maxItems(500)
  items: CreatePurchaseOrderItemRequest[];
}

model CreatePurchaseOrderResponse {
  @encode(string)
  purchase_order_id: int64;

  /** A human-readable result message. */
  message: string;
}

model GetPurchaseOrderRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model GetPurchaseOrderResponse {
  purchase_order: PurchaseOrder;

  /** Full name of the business member who created the order, when known. */
  created_by_name?: string;

  /** Name of the business location the order is delivered to, when it has one. */
  destination_location_name?: string;
}

model GetPurchaseOrderHistoryRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

/** One recorded change to a purchase order. */
model PurchaseOrderHistoryEvent {
  /** What happened: created, sent, approved, cancelled, partially_received, received or other. */
  kind: string;

  /** Whether a person made the change, as opposed to the system. */
  has_actor: boolean;

  /** Full name of the person, when they own or have been a member of the business. */
  actor_name?: string;

  /** When it happened, in UTC (RFC 3339). Left out when the record has no time. */
  occurred_at?: string;
}

model GetPurchaseOrderHistoryResponse {
  /** The order's latest 200 recorded changes, oldest first. */
  events: PurchaseOrderHistoryEvent[];
}

model UpdatePurchaseOrderStatusBody {
  /** Current lifecycle state. */
  @Onkt.required
  status: string;

  /** Per-line quantities submitted by the receiving operator. */
  items: PurchaseOrderItem[];

  /**
   * The warehouse received stock goes into. Omit it to use the default
   * warehouse from ERP Settings.
   */
  @minValueExclusive(0)
  @encode(string)
  warehouse_id?: int64;
}

model UpdatePurchaseOrderStatusRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  @body
  body: UpdatePurchaseOrderStatusBody;
}

model UpdatePurchaseOrderStatusResponse {
  message: string;
}

model ReplacePurchaseOrderItemsBody {
  /** Every line the draft should have, in order. Replaces the current lines. */
  @minItems(1)
  @maxItems(500)
  items: CreatePurchaseOrderItemRequest[];
}

model ReplacePurchaseOrderItemsRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  @body
  body: ReplacePurchaseOrderItemsBody;
}

model ReplacePurchaseOrderItemsResponse {
  message: string;
}

model ApprovePurchaseOrderRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model ApprovePurchaseOrderResponse {
  message: string;
}
