import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.audit.v1;

/**
 * AuditService reads the POS History. Lines are written only by the server,
 * as the events happen, so there is no endpoint to add or change one.
 */
@route("/pos/audit/v1")
interface AuditService {
  /**
   * Returns History lines, newest first. A cashier sees their own lines at
   * their location from the last 24 hours, a manager everyone at the
   * location, and the owner every location. Without a location it answers for
   * every one the caller may read, which the Portal uses.
   */
  @get
  @route("/audit")
  listAudit(...ListAuditRequest): ListAuditResponse;
}
