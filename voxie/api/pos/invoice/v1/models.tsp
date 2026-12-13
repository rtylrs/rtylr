import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.invoice.v1;

/** RegisterInvoice is what the Register shows of a customer's open invoice so the cashier can take a payment against it: what is still due and when, and nothing else from Finance. */
model RegisterInvoice {
  @encode(string)
  id: int64;

  invoice_number: string;

  /** amount_due is what the customer still owes on the invoice, as an exact decimal string such as "45.00". */
  amount_due: string;

  currency: string;

  /** due_date is the day the invoice is due, as YYYY-MM-DD. */
  due_date: string;

  /** overdue is true when the invoice is past its due date or Finance marked it overdue. */
  overdue: boolean;
}

model ListRegisterOpenInvoicesRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** customer_id is the customer the cashier picked. */
  @Onkt.required
  @minValueExclusive(0)
  @query("customer_id")
  @encode(string)
  customer_id: int64;

  /** page is the 1-based page number. */
  @query("page")
  page?: int32;

  /** page_size is the number of rows to return, at most 100. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterOpenInvoicesResponse {
  invoices: RegisterInvoice[];
  has_more: boolean;
}
