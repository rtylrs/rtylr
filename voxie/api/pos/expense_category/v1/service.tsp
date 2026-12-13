import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.expense_category.v1;

/** ExpenseCategoryService serves Finance's expense categories, read-only, to the POS Register under Use the Register. */
@route("/pos/expense-category/v1")
interface ExpenseCategoryService {
  /** Lists the business's expense categories by name. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/categories")
  listRegisterExpenseCategories(...ListRegisterExpenseCategoriesRequest): ListRegisterExpenseCategoriesResponse;
}
