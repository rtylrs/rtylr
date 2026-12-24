import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.reason.v1;

/** One reason a cashier can pick. A built-in reason has a code and no label, so each reader sees it in their own language; a reason the owner wrote has a label and no code. */
model Reason {
  code: string;
  label: string;
}

/** The reasons offered for one kind of action, in the owner's order. The till always adds Other after them, which needs a note. Version 0 means the owner never saved this list, so the built-in reasons are offered. */
model ReasonList {
  /** void, refund, discount, cash, waste, staff_meal or correction. */
  kind: string;

  version: int64;
  reasons: Reason[];

  /** Every built-in reason of this kind, in their own order, so an editor can offer back one the owner removed. */
  built_in: string[];
}

model GetReasonListRequest {
  @Onkt.required
  @minLength(1)
  @maxLength(32)
  kind: string;
}

model GetReasonListResponse {
  list: ReasonList;
}

/** A reason to keep: a built-in reason by its code, or the owner's own by its label. Exactly one of the two. */
model SaveReason {
  @maxLength(64)
  code?: string;

  @maxLength(120)
  label?: string;
}

model SaveReasonListBody {
  /** The version the editor started from; a newer saved version is a conflict. */
  base_version: int64;

  /** At most 50. No reasons leaves only Other. */
  reasons: SaveReason[];
}

model SaveReasonListRequest {
  @Onkt.required
  @minLength(1)
  @maxLength(32)
  kind: string;

  body: SaveReasonListBody;
}

model SaveReasonListResponse {
  list: ReasonList;
}
