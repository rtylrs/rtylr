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
  /** Returns audit log entries filtered by action, entity, or date range. */
  @get
  @route("/audit")
  listAudit(...ListAuditRequest): ListAuditResponse;
}
