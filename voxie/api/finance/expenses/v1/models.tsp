import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace finance.expenses.v1;

/** Expense is a recorded business expense. */
model Expense {
  /** id is the unique identifier for the resource. */
  @encode(string)
  id: int64;

  /** owner_id identifies the tenant that owns the resource. */
  @encode(string)
  owner_id: int64;

  /** category_id is the category id value for this contract. */
  @encode(string)
  category_id?: int64;

  /** amount is the amount value for this contract. */
  amount: float64;

  /** currency is the currency value for this contract. */
  currency: string;

  /** description is the description value for this contract. */
  description: string;

  /** vendor is who was paid, empty when not recorded. */
  vendor: string;

  /** supplier_id is the Operations supplier that was paid. Absent when none was picked: vendor then names who was paid. */
  @encode(string)
  supplier_id?: int64;

  /** supplier_name is that supplier's current name. Absent when the expense names no supplier or the supplier was deleted. */
  supplier_name?: string;

  /** receipt_url links the uploaded receipt, empty when none is attached. */
  receipt_url: string;

  /** payment_method is how it was paid: cash, card, bank_transfer, whish, omt or other. */
  payment_method: string;

  /** is_tax_deductible indicates whether the expense is tax deductible. */
  is_tax_deductible: boolean;

  /** tax_amount is the tax amount recorded for the expense. */
  tax_amount: float64;

  /** notes contains accounting notes for the expense. */
  notes: string;

  /** expense_date is the expense date value for this contract. */
  expense_date: string;

  /** status is the current lifecycle state. */
  status: string;

  /** reference is the number on the receipt, when one was given. */
  reference?: string;

  /** source_type says what created the expense: "pos_register_entry" for one a cashier paid at the till. Absent for one entered in Finance. */
  source_type?: string;

  /** source_id is the record named by source_type: the Register entry's id. */
  @encode(string)
  source_id?: int64;

  /** review_status is "pending" while an expense from the till awaits a manager's review, "approved" once a manager confirmed or corrected it, "rejected" once a manager refused it as a cost, and "none" for an expense entered in Finance. A rejected expense ends as "settled" when the money came back, or "written_off" when it will not. A value in the business's currency counts in reports, except while rejected or settled. */
  review_status?: string;

  /** review_version counts the reviews of an expense from the till. A review sends back the version it saw, so it never replaces one made in between. */
  review_version?: int32;

  /** original_amount is what was paid in original_currency, when that differs from currency: amount is then its value at exchange_rate. */
  original_amount?: float64;

  original_currency?: string;

  /** exchange_rate is how much of original_currency one unit of currency bought, as a decimal string. */
  exchange_rate?: string;

  /** created_at is when the record was created. */
  created_at: string;

  /** updated_at is when the record was last updated. */
  updated_at: string;
}

/** ExpenseCategory groups expenses for reporting. */
model ExpenseCategory {
  /** id is the unique identifier for the resource. */
  @encode(string)
  id: int64;

  /** owner_id identifies the tenant that owns the resource. */
  @encode(string)
  owner_id: int64;

  /** name is the name value for this contract. */
  name: string;

  /** color is the color value for this contract. */
  color: string;

  /** created_at is when the record was created. */
  created_at: string;
}

model CreateExpenseRequest {
  /** category_id is the category id value for this contract. */
  @encode(string)
  category_id?: int64;

  /** amount is the amount value for this contract. */
  @minValue(0)
  amount: float64;

  /** currency is the currency value for this contract. */
  @Onkt.required
  currency: string;

  /** description is the description value for this contract. */
  @Onkt.required
  description: string;

  /** vendor is who was paid, empty when not recorded. */
  vendor: string;

  /** supplier_id is the Operations supplier that was paid, one of this business's. Another business's supplier is refused. */
  @encode(string)
  supplier_id?: int64;

  /** receipt_url links the uploaded receipt, empty when none is attached. */
  receipt_url: string;

  /** payment_method is how it was paid: cash, card, bank_transfer, whish, omt or other. */
  payment_method: string;

  /** is_tax_deductible indicates whether the expense is tax deductible. */
  is_tax_deductible: boolean;

  /** tax_amount is the tax amount recorded for the expense. */
  tax_amount: float64;

  /** notes contains accounting notes for the expense. */
  notes: string;

  /** expense_date is the expense date value for this contract. */
  @Onkt.required
  expense_date: string;
}

model CreateExpenseResponse {
  /** expense_id is the expense id value for this contract. */
  @encode(string)
  expense_id: int64;

  /** message is a human-readable result message. */
  message: string;
}

model DeleteExpenseRequest {
  /** id is the unique identifier for the expense. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model DeleteExpenseResponse {
  /** message is a human-readable result message. */
  message: string;
}

model GetExpenseRequest {
  /** id is the unique identifier for the resource. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

/** RegisterExpenseDetails is what a manager needs to review an expense a cashier paid at the till. */
model RegisterExpenseDetails {
  /** cashier_name is who recorded it at the till. Absent when the name is not known. */
  cashier_name?: string;

  /** location_name is the location it was paid at. */
  location_name?: string;

  /** base_currency is the business's currency: the one the expense is valued in. */
  base_currency: string;

  /** needs_rate is true while the expense has no value in base_currency. It is then corrected with an exchange rate, and cannot be confirmed. */
  needs_rate: boolean;

  /** reviewed_by_name is the manager who last reviewed it. */
  reviewed_by_name?: string;

  /** reviewed_at is when it was last reviewed (RFC 3339). */
  reviewed_at?: string;

  /** review_reason is why it was corrected, rejected, settled or written off, whichever came last. Absent when it was confirmed as recorded. */
  review_reason?: string;
}

model GetExpenseResponse {
  /** expense is the expense value for this contract. */
  expense: Expense;

  /** register is set on an expense from the till only. */
  register?: RegisterExpenseDetails;
}

model ReviewRegisterExpenseBody {
  /** action is "confirm" to keep the expense as recorded, "correct" to replace the fields below, or "reject" to refuse it as a cost: its money is then an amount to recover. A rejected expense takes "settle" when the money came back, or "write_off" to count it as a loss, once and never both. */
  @Onkt.required
  action: string;

  /** review_version is the version the manager saw, 0 before the first review. Required. A review of another version is refused with the code expense_review_stale. */
  @minValue(0)
  review_version?: int32;

  /** category_id is the corrected category. Omitted, the expense has none. Read on "correct" only, like description, vendor and reference. */
  @encode(string)
  category_id?: int64;

  /** description is required on "correct", 500 characters at most. */
  description?: string;

  /** vendor is who was paid, 255 characters at most. */
  vendor?: string;

  /** reference is the number on the receipt, 100 characters at most. */
  reference?: string;

  /** exchange_rate is how much of original_currency one unit of the business's currency buys, as a decimal string. The server works out the value. Omitted, the value stays. Read on "correct", and on "write_off" for an expense that has no value yet. Refused on an expense paid in the business's currency. */
  exchange_rate?: string;

  /** account_id is the Finance account the money of a settled expense came back to: an active asset account of this business, in the currency that was paid, and not one the Register itself keeps. Omitted, it is Cash. Read on "settle" only. */
  @encode(string)
  account_id?: int64;

  /** reason is required on every action but "confirm", 255 characters at most. */
  reason?: string;
}

model ReviewRegisterExpenseRequest {
  /** id is the unique identifier for the resource. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** body carries the review bound from the HTTP payload. */
  @body
  body: ReviewRegisterExpenseBody;
}

model ReviewRegisterExpenseResponse {
  /** expense is the expense after the review. What was paid and its currency never change. */
  expense: Expense;
}

model CreateExpenseCategoryRequest {
  /** name labels the category; names are unique per business, ignoring case. */
  @Onkt.required
  name: string;

  /** color is the swatch shown next to the category. */
  color: string;
}

model CreateExpenseCategoryResponse {
  /** category is the stored category. */
  category: ExpenseCategory;

  /**
   * created is false when a category with the same name already existed and
   * was returned instead of inserting a duplicate.
   */
  created: boolean;
}

model UpdateExpenseCategoryBody {
  /** name labels the category; names are unique per business, ignoring case. */
  @Onkt.required
  name: string;

  /** color is the swatch shown next to the category. */
  color: string;
}

model UpdateExpenseCategoryRequest {
  /** id is the unique identifier for the category. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** body carries updatable category fields bound from the HTTP payload. */
  @body
  body: UpdateExpenseCategoryBody;
}

model UpdateExpenseCategoryResponse {
  /** category is the stored category after the update. */
  category: ExpenseCategory;
}

model DeleteExpenseCategoryRequest {
  /** id is the unique identifier for the category. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model DeleteExpenseCategoryResponse {
  /** message is a human-readable result message. */
  message: string;
}

model ListExpenseCategoriesRequest {}

model ListExpenseCategoriesResponse {
  /** categories is the categories value for this contract. */
  categories: ExpenseCategory[];
}

/** ExpenseSupplier is an active supplier of the business that an expense or a bill can name. */
model ExpenseSupplier {
  /** id is the supplier's identifier, as an expense or a bill names it. */
  @encode(string)
  id: int64;

  /** name is the supplier's name. */
  name: string;
}

model ListExpenseSuppliersRequest {
  /** page is the 1-based page number. */
  @query("page")
  page: int64;

  /** page_size is the number of suppliers to return, 50 when absent and 500 at most. */
  @query("page_size")
  page_size: int64;
}

model ListExpenseSuppliersResponse {
  /** suppliers are the active suppliers, sorted by name. */
  suppliers: ExpenseSupplier[];

  page: int64;
  page_size: int64;
  has_more: boolean;
}

model ListExpensesRequest {
  /** supplier_id lists only the expenses paid to this supplier. Absent, every expense is listed. */
  @query("supplier_id")
  @encode(string)
  supplier_id?: int64;

  @query("page")
  page: int64;

  @query("page_size")
  page_size: int64;
}

model ListExpensesResponse {
  /** expenses is the expenses value for this contract. */
  expenses: Expense[];

  page: int64;
  page_size: int64;
  has_more: boolean;
}

model UpdateExpenseBody {
  /** category_id is the category id value for this contract. */
  @encode(string)
  category_id?: int64;

  /** amount is the amount value for this contract. */
  @minValue(0)
  amount: float64;

  /** currency is the currency value for this contract. */
  @Onkt.required
  currency: string;

  /** description is the description value for this contract. */
  @Onkt.required
  description: string;

  /** vendor is who was paid, empty when not recorded. */
  vendor: string;

  /** supplier_id is the Operations supplier that was paid, one of this business's. Omitted, the expense keeps its supplier; 0 removes it. */
  @encode(string)
  supplier_id?: int64;

  /** receipt_url links the uploaded receipt, empty when none is attached. */
  receipt_url: string;

  /** payment_method is how it was paid: cash, card, bank_transfer, whish, omt or other. */
  payment_method: string;

  /** is_tax_deductible indicates whether the expense is tax deductible. */
  is_tax_deductible: boolean;

  /** tax_amount is the tax amount recorded for the expense. */
  tax_amount: float64;

  /** notes contains accounting notes for the expense. */
  notes: string;

  /** expense_date is the expense date value for this contract. */
  @Onkt.required
  expense_date: string;
}

model UpdateExpenseRequest {
  /** id is the unique identifier for the expense. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** body carries updatable expense fields bound from the HTTP payload. */
  @body
  body: UpdateExpenseBody;
}

model UpdateExpenseResponse {
  /** message is a human-readable result message. */
  message: string;
}

model UpdateExpenseStatusBody {
  /** status is the current lifecycle state - "pending", "approved", or "rejected". Refused on an expense from the till: that one is reviewed with reviewRegisterExpense. */
  @Onkt.required
  status: string;
}

model UpdateExpenseStatusRequest {
  /** id is the unique identifier for the resource. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** body carries status update fields bound from the HTTP payload. */
  @body
  body: UpdateExpenseStatusBody;
}

model UpdateExpenseStatusResponse {
  /** message is a human-readable result message. */
  message: string;
}
