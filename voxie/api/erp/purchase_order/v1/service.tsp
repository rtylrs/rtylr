import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace erp.purchase_order.v1;

/** PurchaseOrderService defines ERP purchase order endpoints. */
@route("/erp/purchase-order/v1")
interface PurchaseOrderService {
  @get
  @route("/purchase-orders")
  listPurchaseOrders(...ListPurchaseOrdersRequest): ListPurchaseOrdersResponse;

  @post
  @route("/purchase-orders")
  createPurchaseOrder(
    ...CreatePurchaseOrderRequest,
  ): CreatePurchaseOrderResponse;

  @get
  @route("/purchase-orders/{id}")
  getPurchaseOrder(...GetPurchaseOrderRequest): GetPurchaseOrderResponse;

  @get
  @route("/purchase-orders/{id}/history")
  getPurchaseOrderHistory(
    ...GetPurchaseOrderHistoryRequest,
  ): GetPurchaseOrderHistoryResponse;

  @patch
  @route("/purchase-orders/{id}/status")
  updatePurchaseOrderStatus(
    ...UpdatePurchaseOrderStatusRequest,
  ): UpdatePurchaseOrderStatusResponse;

  /** Replaces the lines of a draft order. Sent, approved or received orders are refused. */
  @put
  @route("/purchase-orders/{id}/items")
  replacePurchaseOrderItems(
    ...ReplacePurchaseOrderItemsRequest,
  ): ReplacePurchaseOrderItemsResponse;

  @post
  @route("/purchase-orders/{id}/approve")
  approvePurchaseOrder(
    ...ApprovePurchaseOrderRequest,
  ): ApprovePurchaseOrderResponse;
}
