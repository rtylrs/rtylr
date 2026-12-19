-- name: ListTimeOffRequests :many
SELECT t.id, t.owner_id, t.business_id, t.staff_id, t.type, t.start_date, t.end_date, t.days_count,
       t.status, t.reason, t.approved_by, t.approved_at, t.notes, t.created_at, t.updated_at,
       COALESCE(TRIM(CONCAT(s.first_name, ' ', s.last_name)), '') AS staff_name
FROM hr_time_off_requests t
LEFT JOIN hr_staff s ON s.id = t.staff_id AND s.business_id = t.business_id
WHERE t.business_id = ?
  AND (sqlc.narg('only_user_id') IS NULL OR s.user_id = sqlc.narg('only_user_id'))
ORDER BY t.created_at DESC, t.id DESC
LIMIT 500;

-- name: StaffBelongsToUser :one
SELECT COUNT(*) FROM hr_staff WHERE id = ? AND business_id = ? AND user_id = ?;

-- name: CreateTimeOffRequest :execresult
INSERT INTO hr_time_off_requests
(owner_id, business_id, staff_id, type, start_date, end_date, days_count, reason, notes)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: ApproveTimeOffRequest :execresult
UPDATE hr_time_off_requests
SET status = ?, approved_by = ?, approved_at = NOW(), notes = COALESCE(sqlc.narg('notes'), notes), updated_at = NOW()
WHERE id = ? AND business_id = ? AND status = 'pending';

-- name: GetTimeOffNoticeRef :one
-- What a time-off notification says, and whose account the staff member is.
SELECT t.id, t.type, t.start_date, t.end_date, t.reason, s.user_id AS staff_user_id
FROM hr_time_off_requests t
LEFT JOIN hr_staff s ON s.id = t.staff_id AND s.business_id = t.business_id
WHERE t.id = ? AND t.business_id = ?;
