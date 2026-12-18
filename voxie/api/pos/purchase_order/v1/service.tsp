import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.purchase_order.v1;

/** PurchaseOrderService lets the POS Register pick a supplier's open purchase order under Use the Register, without Operations access. */
@route("/pos/purchase-order/v1")
interface PurchaseOrderService {
  /** Lists a supplier's purchase orders that were sent or approved and are not fully received, for this till's location, soonest expected first. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/open-orders")
  listRegisterOpenPurchaseOrders(...ListRegisterOpenPurchaseOrdersRequest): ListRegisterOpenPurchaseOrdersResponse;
}
