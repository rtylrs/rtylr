import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.audit.v1;

/** AuditLog is one line of the POS History. Lines are never changed. */
model AuditLog {
  @encode(string)
  id: int64;

  @encode(string)
  business_id: int64;

  /** branch_id is the location the event happened at. */
  @encode(string)
  branch_id: int64;

  /** terminal_id is the register, when the event came from one. */
  @encode(string)
  terminal_id?: int64;

  @encode(string)
  session_id?: int64;

  /** employee_id is who acted: the PIN employee, else the signed-in account. */
  @encode(string)
  employee_id: int64;

  /** employee_name is that person's name on the location's POS staff list, else their account's name when the business is or was theirs to work in. */
  employee_name?: string;

  /** pos_user_id is the PIN employee's POS staff row, when a PIN was used. */
  @encode(string)
  pos_user_id?: int64;

  /** recorded_by_user_id is the account the device was signed in with. */
  @encode(string)
  recorded_by_user_id?: int64;

  action: string;
  entity_type: string;

  @encode(string)
  entity_id?: int64;

  details?: string;

  /** reason is the reason picked at the till, when the action needs one. */
  reason?: string;

  note?: string;

  /** before_state is the record as it was, as JSON. */
  before_state?: string;

  /** after_state is the record as it became, as JSON. */
  after_state?: string;

  /** corrects_id is the earlier line this line corrects. */
  @encode(string)
  corrects_id?: int64;

  ip_address?: string;

  /** created_at is when the line was written. */
  created_at: string;
}

model ListAuditRequest {
  /** from is the first instant to include, RFC 3339. */
  @Onkt.required
  @query("from")
  from: string;

  /** to is the first instant after the range, RFC 3339. */
  @Onkt.required
  @query("to")
  to: string;

  /**
   * location_id is the till's location. A till always sends it, with its PIN
   * employee's token in X-POS-Operator-Token; it decides what that person may
   * see. Leaving it out reads every location, which needs History at every
   * location.
   */
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** terminal_id keeps one register's lines. */
  @query("terminal_id")
  @encode(string)
  terminal_id: int64;

  /** employee_id keeps one person's lines. */
  @query("employee_id")
  @encode(string)
  employee_id: int64;

  /**
   * group keeps one kind of event: order, register, cash, customer, people,
   * stock, device or print.
   */
  @query("group")
  group: string;

  @query("action")
  action: string;

  @query("entity_type")
  entity_type: string;

  /** Maximum lines to return. Defaults to 50 and is capped at 100. */
  @query("limit")
  limit: int32;

  /** Opaque continuation token from a previous response. */
  @query("cursor")
  cursor: string;
}

model ListAuditResponse {
  logs: AuditLog[];
  next_cursor: string;

  /**
   * scope is what the caller was allowed to see: own (their own lines at
   * this location, last 24 hours), location (everyone at this location) or
   * business (every location).
   */
  scope: string;
}
