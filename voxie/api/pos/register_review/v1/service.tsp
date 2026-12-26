import "@typespec/http";
import "@onkt/typespec";
import "./models.tsp";

using TypeSpec.Http;

namespace pos.register_review.v1;

/** RegisterReviewService lets a manager look back at Register entries at the till. An entry counts from the moment it is recorded, whether or not anyone reviews it. */
@route("/pos/register-review/v1")
interface RegisterReviewService {
  /** Lists the expenses paid from the drawer that wait for a decision. The manager's PIN token is sent in the X-POS-Operator-Token header. */
  @get
  @route("/entries")
  listRegisterReviews(...ListRegisterReviewsRequest): ListRegisterReviewsResponse;

  /** Confirms or rejects one entry. Sending the same decision again answers the same. Refused with a 403 for the manager's own entry, and with a 409 once someone decided otherwise. Confirming an entry someone else confirmed changes nothing. */
  @post
  @route("/decisions")
  decideRegisterReview(...DecideRegisterReviewRequest): DecideRegisterReviewResponse;
}
