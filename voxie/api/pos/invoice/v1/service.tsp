import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.invoice.v1;

/** InvoiceService lets the POS Register see a customer's open invoices under Use the Register, without Finance access. */
@route("/pos/invoice/v1")
interface InvoiceService {
  /** Lists a customer's sent invoices that still have an amount due, oldest due date first. Send the PIN employee's token from verify-pin in the X-POS-Operator-Token header (OneKit contracts cannot declare headers yet, and a query parameter would put the token in URLs); without it the device account must hold Use the Register. */
  @get
  @route("/open-invoices")
  listRegisterOpenInvoices(...ListRegisterOpenInvoicesRequest): ListRegisterOpenInvoicesResponse;
}
