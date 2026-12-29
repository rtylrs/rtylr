import "@typespec/http";
import "@onkt/typespec";
import "./models.tsp";

using TypeSpec.Http;

namespace pos.register_review.v1;

/** RegisterReviewService lets a manager look back at Register entries at the till. An entry counts from the moment it is recorded, whether or not anyone reviews it. */
@route("/pos/register-review/v1")
interface RegisterReviewService {
  /** Lists the entries that wait for a decision. The manager's PIN token is sent in the X-POS-Operator-Token header. */
  @get
  @route("/entries")
  listRegisterReviews(...ListRegisterReviewsRequest): ListRegisterReviewsResponse;

  /** Confirms or rejects one entry. Rejecting an expense takes its cost out of the expenses in Finance. Rejecting any other entry takes its money back the way it came, in the drawer when that is still open. A confirmed entry that is not an expense can still be rejected, with the version its confirm answered. A rejection is final. Sending your own decision again answers the same. Refused with a 403 for the manager's own entry, with a 403 when anyone but an owner or admin rejects a cash in, drop or swap without a PIN, and with a 409 once someone decided otherwise or when the type can only be confirmed. Confirming an entry someone else confirmed changes nothing. */
  @post
  @route("/decisions")
  decideRegisterReview(...DecideRegisterReviewRequest): DecideRegisterReviewResponse;
}
