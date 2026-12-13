import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.expense_category.v1;

/** RegisterExpenseCategory is a Finance expense category as a Register step shows it. */
model RegisterExpenseCategory {
  @encode(string)
  id: int64;

  name: string;
  color: string;
}

model ListRegisterExpenseCategoriesRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** page is the 1-based page number. */
  @query("page")
  page?: int32;

  /** page_size is the number of rows to return, at most 200. */
  @query("page_size")
  page_size?: int32;
}

model ListRegisterExpenseCategoriesResponse {
  categories: RegisterExpenseCategory[];
  has_more: boolean;
}
