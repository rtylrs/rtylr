-- name: ListAuditLogs :many
-- History lines, newest first. A line names its person by their row on the
-- location's POS staff list, which stays after they leave.
SELECT l.id, l.business_id, l.branch_id, l.terminal_id, l.session_id, l.employee_id,
       l.pos_user_id, l.recorded_by_user_id, l.action, l.entity_type, l.entity_id, CAST(l.details AS CHAR) AS details,
       l.reason, l.note, CAST(l.before_state AS CHAR) AS before_state, CAST(l.after_state AS CHAR) AS after_state, l.corrects_id, l.ip_address, l.created_at,
       pu.name AS employee_name
FROM pos_audit_log l
LEFT JOIN pos_users pu
  ON pu.business_id = l.business_id
 AND pu.user_id = l.employee_id
 AND pu.location_id = l.branch_id
WHERE l.business_id = sqlc.arg(business_id)
  AND l.created_at >= sqlc.arg(from_time)
  AND l.created_at < sqlc.arg(to_time)
  AND (sqlc.narg('branch_id') IS NULL OR l.branch_id = sqlc.narg('branch_id'))
  AND (sqlc.narg('terminal_id') IS NULL OR l.terminal_id = sqlc.narg('terminal_id'))
  AND (sqlc.narg('employee_id') IS NULL OR l.employee_id = sqlc.narg('employee_id'))
  AND (sqlc.narg('action_pattern') IS NULL OR l.action LIKE sqlc.narg('action_pattern'))
  AND (sqlc.narg('action') IS NULL OR l.action = sqlc.narg('action'))
  AND (sqlc.narg('entity_type') IS NULL OR l.entity_type = sqlc.narg('entity_type'))
  AND (
    sqlc.narg('cursor_created_at') IS NULL
    OR l.created_at < sqlc.narg('cursor_created_at')
    OR (l.created_at = sqlc.narg('cursor_created_at') AND l.id < sqlc.narg('cursor_id'))
  )
ORDER BY l.created_at DESC, l.id DESC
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

-- name: GetHistoryLineID :one
SELECT id
FROM pos_audit_log
WHERE business_id = sqlc.arg(business_id) AND history_key = sqlc.arg(history_key);
