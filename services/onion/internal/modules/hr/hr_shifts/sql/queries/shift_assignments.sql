-- name: ListRosterAssignments :many
SELECT id, owner_id, business_id, employee_id, shift_id, date, status, published, created_at, updated_at
FROM hr_shift_assignments
WHERE business_id = ? AND date >= ? AND date < ?
ORDER BY date ASC, employee_id ASC
LIMIT ? OFFSET ?;

-- name: CreateShiftAssignment :execresult
INSERT INTO hr_shift_assignments (owner_id, business_id, employee_id, shift_id, date, status)
VALUES (?, ?, ?, ?, ?, 'scheduled');

-- name: GetShiftAssignment :one
SELECT id, owner_id, business_id, employee_id, shift_id, date, status, published, created_at, updated_at
FROM hr_shift_assignments
WHERE business_id = ? AND id = ?;

-- name: PublishRosterAssignments :exec
UPDATE hr_shift_assignments
SET published = TRUE, updated_at = NOW()
WHERE business_id = ? AND date >= ? AND date < ?;

-- name: ListEmployeeAssignmentsForDate :many
SELECT id, owner_id, business_id, employee_id, shift_id, date, status, published, created_at, updated_at
FROM hr_shift_assignments
WHERE business_id = ? AND employee_id = ? AND date = ?
LIMIT ? OFFSET ?;

-- name: ListPublishedEmployeeAssignmentsInRange :many
SELECT a.id, a.owner_id, a.business_id, a.employee_id, a.shift_id, a.date, a.status, a.published,
       s.name AS shift_name, s.start_time, s.end_time, s.color, s.location_id
FROM hr_shift_assignments a
INNER JOIN hr_shifts s ON s.id = a.shift_id AND s.business_id = a.business_id
WHERE a.business_id = ?
  AND a.employee_id = ?
  AND a.published = TRUE
  AND a.date >= ?
  AND a.date < ?
ORDER BY a.date ASC, s.start_time ASC, a.id ASC
LIMIT ? OFFSET ?;
