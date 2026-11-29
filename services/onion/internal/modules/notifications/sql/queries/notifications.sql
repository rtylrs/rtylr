-- name: ListNotifications :many
SELECT id, owner_id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body, type,
       actor_id, subject_type, subject_id, subject_title, context_label, context_color,
       is_read, COALESCE(link,'') AS link, created_at
FROM hub_notifications
WHERE business_id = ? AND user_id = ?
  AND (
    sqlc.narg('cursor_created_at') IS NULL
    OR created_at < sqlc.narg('cursor_created_at')
    OR (created_at = sqlc.narg('cursor_created_at') AND id < sqlc.narg('cursor_id'))
  )
ORDER BY created_at DESC, id DESC
LIMIT ?;

-- name: ListAppNotifications :many
SELECT id, owner_id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body, type,
       actor_id, subject_type, subject_id, subject_title, context_label, context_color,
       is_read, COALESCE(link,'') AS link, created_at
FROM hub_notifications
WHERE business_id = ? AND user_id = ? AND app = ?
ORDER BY created_at DESC, id DESC
LIMIT ? OFFSET ?;

-- name: CountAppNotifications :one
SELECT COUNT(*) FROM hub_notifications
WHERE business_id = ? AND user_id = ? AND app = ?;

-- name: CreateNotification :exec
INSERT INTO hub_notifications (owner_id, business_id, user_id, title, body, type, link)
VALUES (?, ?, ?, ?, ?, ?, ?);

-- A repeated dedupe key for the same recipient is a no-op, so a retried event
-- never shows twice. Zero affected rows means it was already there.
-- name: CreateEventNotification :execresult
INSERT INTO hub_notifications (
    owner_id, business_id, user_id, app, event_type, title, body, type,
    actor_id, subject_type, subject_id, subject_title, context_label, context_color,
    dedupe_key, link
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE id = id;

-- name: MarkNotificationRead :exec
UPDATE hub_notifications
SET is_read = TRUE
WHERE id = ? AND business_id = ? AND user_id = ?;

-- name: MarkAllNotificationsRead :exec
UPDATE hub_notifications
SET is_read = TRUE
WHERE business_id = ? AND user_id = ? AND is_read = FALSE;

-- name: MarkAppNotificationsRead :exec
UPDATE hub_notifications
SET is_read = TRUE
WHERE business_id = ? AND user_id = ? AND app = ? AND is_read = FALSE;
