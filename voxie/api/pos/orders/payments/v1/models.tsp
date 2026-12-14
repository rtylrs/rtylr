import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.orders.payments.v1;

// ── Process Payment ───────────────────────────────────────────────
model ProcessPaymentRequest {
  @minValueExclusive(0)
  @encode(string)
  order_id: int64;

  /** payment_method is cash, card, online, split or on_account. on_account closes the sale with nothing paid: the order's customer owes it, Finance invoices them, no cash part may be sent. Send the order total as amount_paid; the order records nothing taken. */
  @Onkt.required
  payment_method: string;

  @Onkt.required
  @minValueExclusive(0)
  amount_paid?: float64;

  // The cash part of the payment, the money that stays in the drawer. A
  // split tender sends it so the drawer counts only its cash; omitted, an
  // order paid by cash counts its whole total and any other method none.
  @minValue(0)
  cash_amount?: float64;
}

model ProcessPaymentResponse {
  message: string;
}
