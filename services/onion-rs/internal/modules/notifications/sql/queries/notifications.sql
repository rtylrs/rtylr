-- name: ListNotifications :many
SELECT id, owner_id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body, type,
       actor_id, subject_type, subject_id, subject_title, context_label, context_color,
       is_read, needs_action, resolved_at, COALESCE(link,'') AS link, created_at
FROM hub_notifications
WHERE business_id = ? AND user_id = ?
  AND show_in_app = TRUE
  AND (snoozed_until IS NULL OR snoozed_until <= CURRENT_TIMESTAMP)
  AND (sqlc.narg('app') IS NULL OR app = sqlc.narg('app'))
  AND (sqlc.narg('event_pattern') IS NULL OR event_type LIKE sqlc.narg('event_pattern')
       OR event_type LIKE sqlc.narg('event_pattern_also'))
  AND (sqlc.narg('is_read') IS NULL OR is_read = sqlc.narg('is_read'))
  -- Done history: handled needs-action rows since a time; NULL resolved_at fails it.
  AND (sqlc.narg('done_since') IS NULL OR (needs_action = TRUE AND resolved_at >= sqlc.narg('done_since')))
  -- Needs you: asked for action and not handled yet. CountNeedsYou counts the same rows.
  AND (sqlc.arg('needs_you') = FALSE OR (needs_action = TRUE AND resolved_at IS NULL))
  AND (
    sqlc.narg('cursor_created_at') IS NULL
    OR created_at < sqlc.narg('cursor_created_at')
    OR (created_at = sqlc.narg('cursor_created_at') AND id < sqlc.narg('cursor_id'))
  )
ORDER BY created_at DESC, id DESC
LIMIT ?;

-- How many rows ListNotifications gives with needs_you, on every page together.
-- name: CountNeedsYou :one
SELECT COUNT(*) FROM hub_notifications
WHERE business_id = ? AND user_id = ?
  AND show_in_app = TRUE
  AND (snoozed_until IS NULL OR snoozed_until <= CURRENT_TIMESTAMP)
  AND (sqlc.narg('app') IS NULL OR app = sqlc.narg('app'))
  AND (sqlc.narg('event_pattern') IS NULL OR event_type LIKE sqlc.narg('event_pattern')
       OR event_type LIKE sqlc.narg('event_pattern_also'))
  AND (sqlc.narg('is_read') IS NULL OR is_read = sqlc.narg('is_read'))
  AND needs_action = TRUE AND resolved_at IS NULL;

-- name: ListAppNotifications :many
SELECT id, owner_id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body, type,
       actor_id, subject_type, subject_id, subject_title, context_label, context_color,
       is_read, needs_action, resolved_at, COALESCE(link,'') AS link, created_at
FROM hub_notifications
WHERE business_id = ? AND user_id = ? AND app = ?
  AND show_in_app = TRUE
  AND (snoozed_until IS NULL OR snoozed_until <= CURRENT_TIMESTAMP)
ORDER BY created_at DESC, id DESC
LIMIT ? OFFSET ?;

-- name: CountAppNotifications :one
SELECT COUNT(*) FROM hub_notifications
WHERE business_id = ? AND user_id = ? AND app = ?
  AND show_in_app = TRUE
  AND (snoozed_until IS NULL OR snoozed_until <= CURRENT_TIMESTAMP);

-- name: CreateNotification :exec
INSERT INTO hub_notifications (owner_id, business_id, user_id, title, body, type, link)
VALUES (?, ?, ?, ?, ?, ?, ?);

-- A repeated dedupe key for the same recipient is a no-op, so a retried event
-- never shows twice. Zero affected rows means it was already there.
-- name: CreateEventNotification :execresult
INSERT INTO hub_notifications (
    owner_id, business_id, user_id, app, event_type, title, body, type,
    actor_id, subject_type, subject_id, subject_title, context_label, context_color,
    dedupe_key, link, needs_action, show_in_app, email_wanted, email_due_at, push_wanted, push_due_at,
    breakthrough
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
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

-- name: MarkNotificationsReadByIDs :execresult
UPDATE hub_notifications
SET is_read = TRUE
WHERE business_id = ? AND user_id = ? AND id IN (sqlc.slice('ids'));

-- name: MarkNotificationsUnreadByIDs :execresult
UPDATE hub_notifications
SET is_read = FALSE
WHERE business_id = ? AND user_id = ? AND id IN (sqlc.slice('ids'));

-- Done for several at once; rows that never asked for action are only read.
-- name: ResolveNotificationsByIDs :execresult
UPDATE hub_notifications
SET resolved_at = CASE WHEN needs_action = TRUE THEN COALESCE(resolved_at, CURRENT_TIMESTAMP) ELSE resolved_at END,
    is_read = TRUE
WHERE business_id = ? AND user_id = ? AND id IN (sqlc.slice('ids'));

-- name: SnoozeNotificationsByIDs :execresult
UPDATE hub_notifications
SET snoozed_until = sqlc.arg('until'), is_read = FALSE
WHERE business_id = ? AND user_id = ? AND id IN (sqlc.slice('ids'));

-- Done: the reader handled it. It also counts as read.
-- name: ResolveNotification :exec
UPDATE hub_notifications
SET resolved_at = COALESCE(resolved_at, CURRENT_TIMESTAMP), is_read = TRUE
WHERE id = ? AND business_id = ? AND user_id = ? AND needs_action = TRUE;

-- The open rows about one record that an action in the app settles, for every
-- recipient or one of them, and for every event type or one of them.
-- name: ListOpenSubjectRecipients :many
SELECT DISTINCT user_id FROM hub_notifications
WHERE business_id = ? AND app = ? AND subject_type = ? AND subject_id = ?
  AND needs_action = TRUE AND resolved_at IS NULL
  AND (sqlc.narg('user_id') IS NULL OR user_id = sqlc.narg('user_id'))
  AND (sqlc.narg('event_type') IS NULL OR event_type = sqlc.narg('event_type'));

-- name: ResolveSubjectNotifications :exec
UPDATE hub_notifications
SET resolved_at = CURRENT_TIMESTAMP, is_read = TRUE
WHERE business_id = ? AND app = ? AND subject_type = ? AND subject_id = ?
  AND needs_action = TRUE AND resolved_at IS NULL
  AND (sqlc.narg('user_id') IS NULL OR user_id = sqlc.narg('user_id'))
  AND (sqlc.narg('event_type') IS NULL OR event_type = sqlc.narg('event_type'));

-- name: ListUserPreferences :many
SELECT event_type, channel, enabled FROM hub_notification_preferences
WHERE business_id = ? AND user_id = ?;

-- name: ListWorkspaceDefaults :many
SELECT event_type, channel, enabled FROM hub_notification_defaults
WHERE business_id = ?;

-- name: GetUserPreference :many
SELECT enabled FROM hub_notification_preferences
WHERE business_id = ? AND user_id = ? AND event_type = ? AND channel = ?;

-- name: GetWorkspaceDefault :many
SELECT enabled FROM hub_notification_defaults
WHERE business_id = ? AND event_type = ? AND channel = ?;

-- name: UpsertUserPreference :exec
INSERT INTO hub_notification_preferences (business_id, user_id, event_type, channel, enabled)
VALUES (?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE enabled = VALUES(enabled);

-- name: UpsertWorkspaceDefault :exec
INSERT INTO hub_notification_defaults (business_id, event_type, channel, enabled, updated_by)
VALUES (?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE enabled = VALUES(enabled), updated_by = VALUES(updated_by);

-- name: DeleteUserPreferences :exec
DELETE FROM hub_notification_preferences WHERE business_id = ? AND user_id = ?;

-- name: GetDeliverySettings :many
SELECT email_mode, digest_time, timezone, quiet_enabled, quiet_start, quiet_end, quiet_days, paused_until
FROM hub_notification_settings
WHERE business_id = ? AND user_id = ?;

-- name: UpsertDeliverySettings :exec
INSERT INTO hub_notification_settings (
    business_id, user_id, email_mode, digest_time, timezone, quiet_enabled, quiet_start, quiet_end, quiet_days
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE
    email_mode = VALUES(email_mode), digest_time = VALUES(digest_time), timezone = VALUES(timezone),
    quiet_enabled = VALUES(quiet_enabled), quiet_start = VALUES(quiet_start),
    quiet_end = VALUES(quiet_end), quiet_days = VALUES(quiet_days);

-- Pauses email and push until a time, or resumes them with NULL. A person
-- with no settings yet gets the default row.
-- name: SetPausedUntil :exec
INSERT INTO hub_notification_settings (business_id, user_id, paused_until)
VALUES (?, ?, sqlc.narg('paused_until'))
ON DUPLICATE KEY UPDATE paused_until = VALUES(paused_until);

-- After a pause ends early or is shortened, held email and push become due
-- at the new end, never sooner than their usual grace after creation.
-- name: ReleaseHeldEmail :exec
UPDATE hub_notifications
SET email_due_at = GREATEST(created_at + INTERVAL 5 MINUTE, sqlc.arg('due'))
WHERE business_id = sqlc.arg('business_id') AND user_id = sqlc.arg('user_id')
  AND emailed_at IS NULL AND email_due_at > sqlc.arg('held_after');

-- name: ReleaseHeldPush :exec
UPDATE hub_notifications
SET push_due_at = GREATEST(created_at + INTERVAL 1 MINUTE, sqlc.arg('due'))
WHERE business_id = sqlc.arg('business_id') AND user_id = sqlc.arg('user_id')
  AND pushed_at IS NULL AND push_due_at > sqlc.arg('held_after');

-- name: ListMutes :many
SELECT app, subject_type, subject_id, subject_title, context_label, created_at
FROM hub_notification_mutes
WHERE business_id = ? AND user_id = ?
ORDER BY created_at DESC
LIMIT 200;

-- name: IsMuted :one
SELECT COUNT(*) FROM hub_notification_mutes
WHERE business_id = ? AND user_id = ? AND app = ? AND subject_type = ? AND subject_id = ?;

-- A mute is taken from one of the person's own notifications, so nobody can
-- mute a record they were never told about.
-- name: MuteNotificationSubject :execresult
INSERT IGNORE INTO hub_notification_mutes (business_id, user_id, app, subject_type, subject_id, subject_title, context_label)
SELECT n.business_id, n.user_id, n.app, n.subject_type, n.subject_id, n.subject_title, n.context_label
FROM hub_notifications n
WHERE n.id = ? AND n.business_id = ? AND n.user_id = ? AND n.subject_type <> '' AND n.subject_id IS NOT NULL;

-- name: DeleteMute :exec
DELETE FROM hub_notification_mutes
WHERE business_id = ? AND user_id = ? AND app = ? AND subject_type = ? AND subject_id = ?;

-- A NULL time brings a snoozed notification back now. It comes back unread.
-- name: SnoozeNotification :execresult
UPDATE hub_notifications
SET snoozed_until = sqlc.narg('until'), is_read = FALSE
WHERE id = ? AND business_id = ? AND user_id = ?;

-- name: ListSnoozedNotifications :many
SELECT id, app, title, subject_type, subject_id, subject_title, context_label, snoozed_until
FROM hub_notifications
WHERE business_id = ? AND user_id = ? AND snoozed_until > CURRENT_TIMESTAMP
ORDER BY snoozed_until
LIMIT 200;

-- name: GetNotificationSubject :many
SELECT subject_type, subject_id FROM hub_notifications
WHERE id = ? AND business_id = ? AND user_id = ?;

-- Rows whose instant email is due, oldest first, grouped by recipient so a
-- person's pending rows go out as one email.
-- name: ListDueEmailRows :many
SELECT id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body,
       actor_id, subject_type, subject_id, subject_title, context_label,
       COALESCE(link,'') AS link, is_read, resolved_at, created_at, breakthrough
FROM hub_notifications
WHERE email_due_at IS NOT NULL AND email_due_at <= sqlc.arg('now') AND emailed_at IS NULL
ORDER BY business_id, user_id, id
LIMIT ?;

-- Claiming sets emailed_at first, so a row is never in two emails.
-- name: ClaimEmailRows :execresult
UPDATE hub_notifications SET emailed_at = sqlc.arg('at')
WHERE id IN (sqlc.slice('ids')) AND emailed_at IS NULL;

-- name: ReleaseEmailRows :exec
UPDATE hub_notifications SET emailed_at = NULL WHERE id IN (sqlc.slice('ids'));

-- name: DropEmailDue :exec
UPDATE hub_notifications SET email_due_at = NULL WHERE id IN (sqlc.slice('ids'));

-- name: DeferEmailDue :exec
UPDATE hub_notifications SET email_due_at = sqlc.arg('due') WHERE id IN (sqlc.slice('ids'));

-- name: ListDigestSettings :many
SELECT business_id, user_id, digest_time, timezone, last_digest_at, paused_until
FROM hub_notification_settings
WHERE email_mode = 'digest'
ORDER BY business_id, user_id
LIMIT ? OFFSET ?;

-- What a daily summary covers: still unread and open, wanted by email, not
-- sent before, and newer than the last summary.
-- name: ListDigestRows :many
SELECT id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body,
       actor_id, subject_type, subject_id, subject_title, context_label,
       COALESCE(link,'') AS link, is_read, resolved_at, created_at
FROM hub_notifications
WHERE business_id = ? AND user_id = ? AND email_wanted = TRUE AND emailed_at IS NULL
  AND is_read = FALSE AND resolved_at IS NULL AND created_at > sqlc.arg('since')
ORDER BY id DESC
LIMIT 50;

-- name: SetLastDigest :exec
UPDATE hub_notification_settings SET last_digest_at = ? WHERE business_id = ? AND user_id = ?;

-- name: GetProfileLanguage :many
SELECT language FROM hub_notification_profiles WHERE user_id = ?;

-- name: UpsertProfileLanguage :exec
INSERT INTO hub_notification_profiles (user_id, language) VALUES (?, ?)
ON DUPLICATE KEY UPDATE language = VALUES(language);

-- name: InsertUnsubscribeToken :exec
INSERT INTO hub_notification_unsubscribe_tokens (token_hash, business_id, user_id, event_type)
VALUES (?, ?, ?, ?);

-- name: GetUnsubscribeToken :many
SELECT business_id, user_id, event_type FROM hub_notification_unsubscribe_tokens
WHERE token_hash = ? AND created_at > sqlc.arg('not_before');

-- name: DeleteOldUnsubscribeTokens :exec
DELETE FROM hub_notification_unsubscribe_tokens WHERE created_at < ? LIMIT 5000;

-- Rows whose push is due, grouped by recipient.
-- name: ListDuePushRows :many
SELECT id, business_id, user_id, app, event_type, title, COALESCE(body,'') AS body,
       actor_id, subject_type, subject_id, subject_title, context_label,
       COALESCE(link,'') AS link, is_read, resolved_at, created_at, breakthrough
FROM hub_notifications
WHERE push_due_at IS NOT NULL AND push_due_at <= sqlc.arg('now') AND pushed_at IS NULL
ORDER BY business_id, user_id, id
LIMIT ?;

-- name: ClaimPushRows :execresult
UPDATE hub_notifications SET pushed_at = sqlc.arg('at')
WHERE id IN (sqlc.slice('ids')) AND pushed_at IS NULL;

-- name: ReleasePushRows :exec
UPDATE hub_notifications SET pushed_at = NULL WHERE id IN (sqlc.slice('ids'));

-- name: DropPushDue :exec
UPDATE hub_notifications SET push_due_at = NULL WHERE id IN (sqlc.slice('ids'));

-- name: DeferPushDue :exec
UPDATE hub_notifications SET push_due_at = sqlc.arg('due') WHERE id IN (sqlc.slice('ids'));

-- name: UpsertPushSubscription :exec
INSERT INTO hub_notification_push_subscriptions (user_id, endpoint, endpoint_hash, p256dh, auth)
VALUES (?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE endpoint = VALUES(endpoint), p256dh = VALUES(p256dh), auth = VALUES(auth), updated_at = CURRENT_TIMESTAMP;

-- name: ListPushSubscriptions :many
SELECT id, endpoint, p256dh, auth FROM hub_notification_push_subscriptions
WHERE user_id = ?
ORDER BY updated_at DESC, id DESC;

-- name: DeletePushSubscription :exec
DELETE FROM hub_notification_push_subscriptions WHERE user_id = ? AND endpoint_hash = ?;

-- name: DeletePushSubscriptionByID :exec
DELETE FROM hub_notification_push_subscriptions WHERE id = ?;

-- A browser belongs to whoever subscribed it last: someone else signing in
-- on a shared computer takes it over.
-- name: DeletePushEndpointForOthers :exec
DELETE FROM hub_notification_push_subscriptions WHERE endpoint_hash = ? AND user_id <> ?;
