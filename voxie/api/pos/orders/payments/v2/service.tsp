import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.orders.payments.v2;

@route("/pos/orders/payments/v2")
interface GiftPaymentService {
  @post
  @route("/orders/{order_id}/payment")
  settleGiftPayment(...SettleGiftPaymentRequest): SettleGiftPaymentResponse;
}
