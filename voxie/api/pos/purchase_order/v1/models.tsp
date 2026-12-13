import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.purchase_order.v1;

/** RegisterPurchaseOrderItem is one line the cashier can tick as arrived: the product and how much is still expected. It carries no costs. */
model RegisterPurchaseOrderItem {
  @encode(string)
  id: int64;

  @encode(string)
  product_id: int64;

  product_name: string;

  /** unit is how the product is counted, such as pcs, kg or l. */
  unit: string;

  /** quantity_ordered is an exact decimal string such as "12.000". */
  quantity_ordered: string;

  /** quantity_received is what has arrived so far, as an exact decimal string. */
  quantity_received: string;

  /** quantity_expected is what is still to arrive, never below zero, as an exact decimal string. */
  quantity_expected: string;
}

/** RegisterPurchaseOrder is a supplier's open purchase order for this till's location, with the lines still expected. */
model RegisterPurchaseOrder {
  @encode(string)
  id: int64;

  po_number: string;

  /** expected_delivery is the day the order is expected, as YYYY-MM-DD. Empty when none was set. */
  expected_delivery: string;

  items: RegisterPurchaseOrderItem[];
}

model ListRegisterOpenPurchaseOrdersRequest {
  /** location_id is the till's location; Use the Register is checked there, and only orders for this location or for no location are listed. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** supplier_id is the supplier the cashier picked. */
  @Onkt.required
  @minValueExclusive(0)
  @query("supplier_id")
  @encode(string)
  supplier_id: int64;

  /** page is the 1-based page number. */
  @query("page")
  page?: int32;

  /** page_size is the number of orders to return, at most 20. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterOpenPurchaseOrdersResponse {
  purchase_orders: RegisterPurchaseOrder[];
  has_more: boolean;
}
