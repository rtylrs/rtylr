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

  /** amount_paid is what the customer handed over, at least the order total. 0 is allowed only when the order costs nothing, for example a free product or a full discount: the sale is then recorded as paid with nothing taken. on_account always needs an amount above 0. */
  @Onkt.required
  @minValue(0)
  amount_paid?: float64;

  // The cash part of the payment, the money that stays in the drawer. A
  // split tender sends it so the drawer counts only its cash; omitted, an
  // order paid by cash counts its whole total and any other method none.
  @minValue(0)
  cash_amount?: float64;

  /** cash_tendered is the cash the customer handed over, one line per currency, when the business takes more than one currency. Omitted, the cash part is in the order's own currency as before. Together with change_given it must cover the cash part at the lines' rates. */
  @maxItems(10)
  cash_tendered?: CashLine[];

  /** change_given is the change handed back, one line per currency; it may be in a currency the customer did not pay in. Sent only with cash_tendered. */
  @maxItems(10)
  change_given?: CashLine[];

  /** order_exchange_rate is the till's rate for the order's own currency (1 base = X), as a decimal string, used to value the cash part against cash_tendered and change_given. Sent with cash_tendered when the order's currency is not the base, so a sale made offline is valued at the rates the till had. Omitted, the rate of a line in the order's currency is used, otherwise the server's rate in use. */
  @maxLength(32)
  order_exchange_rate?: string;
}

/** CashLine is cash in one currency that went into or out of the drawer for a sale. */
model CashLine {
  /** currency is any currency the business accepts at the till: its base, the ones it added, or the location's own. */
  @maxLength(10)
  currency: string;

  /** amount may carry no more decimals than the currency takes. */
  @minValueExclusive(0)
  amount: float64;

  /** exchange_rate is the rate the till used: how much of currency one unit of the base currency buys (1 USD = 89500 LBP), as a decimal string. A sale made offline sends the rate the till had then, and it is kept; a big gap from the server's rate marks the line for review but never refuses the sale. Omitted, the server's rate in use is recorded. */
  @maxLength(32)
  exchange_rate?: string;
}

model ProcessPaymentResponse {
  message: string;
}
