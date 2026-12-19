-- name: InsertFact :exec
INSERT INTO finance_outbox (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at)
VALUES (?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE id = id;

-- name: PendingFacts :many
SELECT id, business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at
FROM finance_outbox WHERE relayed_at IS NULL ORDER BY id LIMIT ?;

-- name: MarkRelayed :exec
UPDATE finance_outbox SET relayed_at = CURRENT_TIMESTAMP WHERE id = ? AND relayed_at IS NULL;

-- name: FactPayload :one
-- One fact the business published, waiting or relayed, by its key.
SELECT payload FROM finance_outbox
WHERE business_id = ? AND dedupe_key = ?;
