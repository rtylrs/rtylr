import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.bill.v1;

/** RegisterBill is what the Register shows of a supplier's open bill so the cashier can pay it: what is still owed and when it is due, and nothing else from Finance. */
model RegisterBill {
  @encode(string)
  id: int64;

  /** description is the bill's note, such as the supplier's invoice number. Empty when it has none. */
  description: string;

  /** purchase_order_id is the purchase order the bill is for, absent when it has none. */
  @encode(string)
  purchase_order_id?: int64;

  /** amount_owed is what is still owed on the bill, as an exact decimal string such as "120.50". */
  amount_owed: string;

  currency: string;

  /** due_date is the day the bill is due, as YYYY-MM-DD. */
  due_date: string;

  /** overdue is true when the bill is past its due date or Finance marked it overdue. */
  overdue: boolean;
}

model ListRegisterOpenBillsRequest {
  /** location_id is the till's location; Use the Register is checked there. */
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

  /** page_size is the number of rows to return, at most 100. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterOpenBillsResponse {
  bills: RegisterBill[];
  has_more: boolean;
}
