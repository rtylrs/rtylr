import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.bill.v1;

/** BillService lets the POS Register see a supplier's open bills under Use the Register, without Finance access. */
@route("/pos/bill/v1")
interface BillService {
  /** Lists a supplier's unpaid bills, oldest due date first. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/open-bills")
  listRegisterOpenBills(...ListRegisterOpenBillsRequest): ListRegisterOpenBillsResponse;
}
