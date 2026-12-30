import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace finance.expenses.v1;

/** ExpensesService defines expense tracking endpoints. */
@route("/finance/expenses/v1")
interface ExpensesService {
  @get
  @route("/expenses")
  listExpenses(...ListExpensesRequest): ListExpensesResponse;

  @post
  @route("/expenses")
  createExpense(...CreateExpenseRequest): CreateExpenseResponse;

  @put
  @route("/expenses/{id}")
  updateExpense(...UpdateExpenseRequest): UpdateExpenseResponse;

  @delete
  @route("/expenses/{id}")
  deleteExpense(...DeleteExpenseRequest): DeleteExpenseResponse;

  @get
  @route("/expenses/{id}")
  getExpense(...GetExpenseRequest): GetExpenseResponse;

  @patch
  @route("/expenses/{id}/status")
  updateExpenseStatus(
    ...UpdateExpenseStatusRequest,
  ): UpdateExpenseStatusResponse;

  /** Reviews an expense a cashier paid at the till: confirms, corrects or rejects it, then settles or writes off a rejected one. Sending the same confirm or correct again succeeds and changes nothing; the other actions happen once, and a repeat is refused with 409. */
  @patch
  @route("/expenses/{id}/review")
  reviewRegisterExpense(
    ...ReviewRegisterExpenseRequest,
  ): ReviewRegisterExpenseResponse;

  /** Lists the suppliers a new expense or bill can name, by name. Needs the right to create expenses or to manage bills. */
  @get
  @route("/suppliers")
  listExpenseSuppliers(
    ...ListExpenseSuppliersRequest,
  ): ListExpenseSuppliersResponse;

  @get
  @route("/categories")
  listExpenseCategories(
    ...ListExpenseCategoriesRequest,
  ): ListExpenseCategoriesResponse;

  @post
  @route("/categories")
  createExpenseCategory(
    ...CreateExpenseCategoryRequest,
  ): CreateExpenseCategoryResponse;

  @put
  @route("/categories/{id}")
  updateExpenseCategory(
    ...UpdateExpenseCategoryRequest,
  ): UpdateExpenseCategoryResponse;

  @delete
  @route("/categories/{id}")
  deleteExpenseCategory(
    ...DeleteExpenseCategoryRequest,
  ): DeleteExpenseCategoryResponse;
}
