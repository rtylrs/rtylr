import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.orders.refunds.v1;

// ── Process Refund ────────────────────────────────────────────────
model ProcessRefundRequest {
  @minValueExclusive(0)
  @encode(string)
  order_id: int64;

  @Onkt.required
  @minValueExclusive(0)
  amount?: float64;

  /** cash_amount is the part of amount handed back in cash, from 0 to amount and never more than the cash left on the order. Absent when the till does not say: the refund then counts as all cash on a cash order and as none on any other. */
  @minValue(0)
  cash_amount?: float64;

  @Onkt.required
  reason: string;

  /** note is what the cashier added to the reason; required when the reason is other. It is kept on the History line. */
  @maxLength(1000)
  note?: string;
}

model ProcessRefundResponse {
  @encode(string)
  refund_id: int64;

  message: string;
}
