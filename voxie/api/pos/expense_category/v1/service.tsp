import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.expense_category.v1;

/** ExpenseCategoryService serves Finance's expense categories, read-only, to the POS Register under Use the Register. */
@route("/pos/expense-category/v1")
interface ExpenseCategoryService {
  /** Lists the business's expense categories by name. */
  @get
  @route("/categories")
  listRegisterExpenseCategories(...ListRegisterExpenseCategoriesRequest): ListRegisterExpenseCategoriesResponse;
}
