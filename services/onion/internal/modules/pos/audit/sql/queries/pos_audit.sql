-- name: ListAuditLogs :many
SELECT id, business_id, branch_id, terminal_id, employee_id, action, entity_type, entity_id, details, ip_address, created_at
FROM pos_audit_log
WHERE business_id = ?
  AND (sqlc.narg('action') IS NULL OR action = sqlc.narg('action'))
  AND (sqlc.narg('entity_type') IS NULL OR entity_type = sqlc.narg('entity_type'))
  AND (sqlc.narg('employee_id') IS NULL OR employee_id = sqlc.narg('employee_id'))
  AND (sqlc.narg('start_date') IS NULL OR created_at >= sqlc.narg('start_date'))
  AND (sqlc.narg('end_date') IS NULL OR created_at <= sqlc.narg('end_date'))
  AND (
    sqlc.narg('cursor_created_at') IS NULL
    OR created_at < sqlc.narg('cursor_created_at')
    OR (created_at = sqlc.narg('cursor_created_at') AND id < sqlc.narg('cursor_id'))
  )
ORDER BY created_at DESC, id DESC
LIMIT ?;

-- name: CreateAuditLog :execresult
-- Appends one History line. A retry with the same history_key in the same
-- business changes nothing and returns the existing line's id. An empty
-- before or after state is stored as NULL: with interpolateParams the driver
-- writes it as the literal '', which a JSON column refuses.
INSERT INTO pos_audit_log (
    business_id, branch_id, terminal_id, session_id, employee_id, pos_user_id, recorded_by_user_id,
    action, entity_type, entity_id, details, reason, note, before_state, after_state, corrects_id,
    history_key, ip_address
) VALUES (
    sqlc.arg(business_id), sqlc.arg(branch_id), sqlc.narg(terminal_id), sqlc.narg(session_id),
    sqlc.arg(employee_id), sqlc.narg(pos_user_id), sqlc.narg(recorded_by_user_id),
    sqlc.arg(action), sqlc.arg(entity_type), sqlc.narg(entity_id), sqlc.arg(details),
    sqlc.arg(reason), sqlc.arg(note), NULLIF(sqlc.arg(before_state), ''), NULLIF(sqlc.arg(after_state), ''),
    sqlc.narg(corrects_id), sqlc.narg(history_key), sqlc.narg(ip_address)
)
ON DUPLICATE KEY UPDATE id = LAST_INSERT_ID(id);

-- name: GetHistoryLineAfter :one
SELECT after_state
FROM pos_audit_log
WHERE business_id = sqlc.arg(business_id) AND history_key = sqlc.arg(history_key);
