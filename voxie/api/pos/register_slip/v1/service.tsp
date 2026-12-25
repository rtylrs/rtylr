import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.register_slip.v1;

/** RegisterSlipService notes that a Register entry's slip was printed at the till. */
@route("/pos/register-slip/v1")
interface RegisterSlipService {
  /** Writes one "slip printed" History line for the entry, under Use the Register at its location. Only the first print is written. */
  @post
  @route("/prints")
  recordSlipPrint(...RecordSlipPrintRequest): RecordSlipPrintResponse;
}
