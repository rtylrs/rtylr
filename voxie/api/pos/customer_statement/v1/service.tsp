import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.customer_statement.v1;

/** CustomerStatementService lets a till read what a customer bought on account, paid, left as a deposit and still owes, under Use the Register. */
@route("/pos/customer-statement/v1")
interface CustomerStatementService {
  /** Returns the customer's statement for a period, one per currency. A period with too many lines for one statement is refused, never cut short. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/statement")
  getCustomerStatement(...GetCustomerStatementRequest): GetCustomerStatementResponse;
}
