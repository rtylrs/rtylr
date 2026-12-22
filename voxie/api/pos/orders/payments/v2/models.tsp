import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.orders.payments.v2;

model TenderLine {
  /** cash, card, other or gift_card. */
  @Onkt.required
  method: string;

  @Onkt.required
  @minValue(1)
  @maxValue(9999999999)
  @encode(string)
  amount_cents: int64;

  /** Required only for gift_card. */
  @maxLength(50)
  code?: string;
}

model SettleGiftPaymentRequest {
  @minValueExclusive(0)
  @encode(string)
  order_id: int64;

  /** Include at least one gift card and exactly cover the order total, without tips or change. The first method wins ties. */
  @Onkt.required
  @minItems(1)
  @maxItems(10)
  tenders: TenderLine[];

  /** Confirm a prior settlement with the same key, order and tenders. Never start a new payment when true. */
  replay_only?: boolean;
}

model SettleGiftPaymentResponse {
  @Onkt.required
  @encode(string)
  order_id: int64;

  message: string;
}
