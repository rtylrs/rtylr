-- name: ListUndispatchedEvents :many
SELECT id, business_id, event_type, subject_type, subject_id, payload, occurred_at
FROM platform_events
WHERE dispatched_at IS NULL
ORDER BY id ASC
LIMIT ?;

-- name: MarkEventDispatched :execresult
UPDATE platform_events
SET dispatched_at = NOW()
WHERE id = ? AND dispatched_at IS NULL;

-- name: InsertEvent :exec
INSERT INTO platform_events
    (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at)
VALUES (?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE id = id;

-- ListDispatchedEventsOfType pages the facts of one type dispatched since a
-- time, for a worker that catches up on facts a previous release acknowledged
-- without acting on them. Like ListUndispatchedEvents it reads every business;
-- the reader acts on each fact under its own business. The range on
-- dispatched_at uses idx_platform_events_pending.
-- name: ListDispatchedEventsOfType :many
SELECT id, business_id, event_type, subject_type, subject_id, payload, occurred_at, dispatched_at
FROM platform_events
WHERE event_type = sqlc.arg(event_type)
  AND dispatched_at >= sqlc.arg(since)
  AND id > sqlc.arg(after_id)
ORDER BY id ASC
LIMIT ?;
