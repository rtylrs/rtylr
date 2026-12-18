import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.reason.v1;

/** ReasonService serves the reasons a cashier picks from when voiding, refunding or discounting an order, or recording cash at the Register. The owner edits them in Dash. */
@route("/pos/reason/v1")
interface ReasonService {
  /** Reads one list. Open to every member of the business: the till offers it and Dash edits it. */
  @get
  @route("/lists/{kind}")
  getReasonList(...GetReasonListRequest): GetReasonListResponse;

  /** Saves a whole list as its next version. Needs the business settings permission. */
  @put
  @route("/lists/{kind}")
  saveReasonList(...SaveReasonListRequest): SaveReasonListResponse;
}
