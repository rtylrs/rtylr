import "@typespec/http";
import "@onkt/typespec";
import "../../cash/v1/models.tsp";

using TypeSpec.Http;

namespace pos.register_review.v1;

model ListRegisterReviewsRequest {
  /** location_id is the location whose entries are read. The manager must be able to approve cash there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id?: int64;

  /** cursor is next_cursor of the page before, to read the entries after it. */
  @query("cursor")
  @encode(string)
  cursor?: int64;

  /**
   * types are the entry types the caller can show, separated by commas: expense, cash_in, cash_out, drop, swap_out, customer_payment, customer_deposit, delivery_on_account. swap_out stands for both legs of a currency swap. A type that is not reviewed is left out. Without types only expenses are read, so a till never gets an entry it has no words for.
   */
  @query("types")
  types?: string;
}

/** A Register entry a manager has not decided on yet. */
model RegisterReview {
  entry: pos.cash.v1.CashMovement;

  /** swap_in is the money that came in, when entry is the money that went out of a currency swap. Both are decided on together, through entry. */
  swap_in?: pos.cash.v1.CashMovement;

  /** review_version is sent back with the decision, so a decision never lands on an entry someone else decided in the meantime. */
  review_version: int32;

  /** employee_name is who recorded the entry, when they signed in with a PIN. */
  employee_name?: string;

  category_name?: string;

  /** customer_name is who paid, for a customer payment or deposit. */
  customer_name?: string;

  /** own is true for an entry the caller recorded. Someone else has to decide on it. */
  own: boolean;

  /** without_pin is true when the entry was recorded under the till's own account, so nobody is named. */
  without_pin: boolean;

  /** can_reject is false for a type that can only be confirmed. It is also false for a cash in, drop or swap without a PIN, unless the caller is an owner or admin of the business. */
  can_reject: boolean;

  /** needs_rate is true for an expense that still has no value in the business currency. It can be rejected here, and only be confirmed in Finance, which asks for the rate. */
  needs_rate: boolean;

  /** has_goods is true when goods came with the entry. A rejection does not take their stock back. */
  has_goods: boolean;
}

model ListRegisterReviewsResponse {
  /** reviews are the entries waiting for a decision, in the order they reached the server. One recorded offline counts from when the till synced it. */
  reviews: RegisterReview[];

  /** next_cursor is missing on the last page. */
  @encode(string)
  next_cursor?: int64;

  /** waiting is how many entries of these types at the location the caller can decide on, their own left out. A currency swap counts once. */
  waiting: int32;
}

model DecideRegisterReviewRequest {
  /** location_id is the location the entry was recorded at. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  entry_id?: int64;

  /** action is "confirm" or "reject". */
  @Onkt.required
  action?: string;

  /** reason is why the entry is rejected, in the manager's words. Required to reject, ignored to confirm. */
  @maxLength(255)
  reason?: string;

  /** review_version is the version the manager looked at. 0 for an undecided entry. The decision on an expense is changed in Finance. Any other entry that was confirmed can be rejected with the version that confirm answered. */
  @Onkt.required
  @minValue(0)
  review_version?: int32;

  /** operator_token is the token verify-pin returned to the manager. Sensitive: do not log this field. */
  @Onkt.required
  @minLength(1)
  @maxLength(4096)
  operator_token?: string;
}

model DecideRegisterReviewResponse {
  @encode(string)
  entry_id: int64;

  /** review_status is "approved" or "rejected", or "voided" when the cashier undid the entry right after it was confirmed. */
  review_status: string;

  review_version: int32;
}
