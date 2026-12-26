import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.receipt.v1;

model ReceiptItem {
  name: string;
  qty: float64;
  price: float64;
  note?: string;
}

/** Receipt is the receipt of a paid order, or of an online order that may not be paid yet. */
model Receipt {
  @encode(string)
  id: int64;

  order_number: string;
  customer_name: string;
  total: float64;

  /** payment_method is "cash" by default, so it names a payment only once payment_status says there is one. */
  payment_method: string;

  /** payment_status is unpaid, partial, paid or refunded. */
  payment_status: string;

  /** paid_at is the date of the order when no payment date is recorded. */
  paid_at: string;

  /** Optional preview fields when supplied with a receipt summary. */
  note?: string;
  delivery_address?: string;
  items?: ReceiptItem[];
}

model EmailReceiptRequest {
  /** id is the unique identifier for the receipt. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** Recipient email address for the receipt. */
  @Onkt.required
  email: string;
}

model EmailReceiptResponse {
  message: string;
}

model ListReceiptsRequest {
  @query("from")
  from_date: string;

  @query("to")
  to_date: string;
}

model ListReceiptsResponse {
  receipts: Receipt[];
}
