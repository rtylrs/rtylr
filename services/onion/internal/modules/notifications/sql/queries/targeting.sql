-- Following. An automatic follow never overrides an explicit choice.
-- name: FollowAuto :exec
INSERT INTO hub_notification_follows (business_id, app, subject_type, subject_id, user_id, following, reason)
VALUES (?, ?, ?, ?, ?, TRUE, ?)
ON DUPLICATE KEY UPDATE user_id = user_id;

-- name: SetFollowing :exec
INSERT INTO hub_notification_follows (business_id, app, subject_type, subject_id, user_id, following, reason)
VALUES (?, ?, ?, ?, ?, ?, 'manual')
ON DUPLICATE KEY UPDATE following = VALUES(following), reason = 'manual';

-- name: ListFollows :many
SELECT user_id, following FROM hub_notification_follows
WHERE business_id = ? AND app = ? AND subject_type = ? AND subject_id = ?
ORDER BY user_id
LIMIT 2000;

-- name: GetFollow :many
SELECT following FROM hub_notification_follows
WHERE business_id = ? AND app = ? AND subject_type = ? AND subject_id = ? AND user_id = ?;

-- Levels for a container such as a project.
-- name: UpsertLevel :exec
INSERT INTO hub_notification_levels (business_id, user_id, app, scope_type, scope_id, level)
VALUES (?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE level = VALUES(level);

-- name: DeleteLevel :exec
DELETE FROM hub_notification_levels
WHERE business_id = ? AND user_id = ? AND app = ? AND scope_type = ? AND scope_id = ?;

-- name: ListScopeLevels :many
SELECT user_id, level FROM hub_notification_levels
WHERE business_id = ? AND app = ? AND scope_type = ? AND scope_id = ?
ORDER BY user_id
LIMIT 5000;

-- name: ListUserLevels :many
SELECT app, scope_type, scope_id, level FROM hub_notification_levels
WHERE business_id = ? AND user_id = ?
ORDER BY app, scope_type, scope_id
LIMIT 1000;

-- name: CountUserLevels :one
SELECT COUNT(*) FROM hub_notification_levels WHERE business_id = ? AND user_id = ?;

-- Keywords.
-- name: ListKeywords :many
SELECT keyword FROM hub_notification_keywords
WHERE business_id = ? AND user_id = ?
ORDER BY keyword;

-- name: DeleteKeywords :exec
DELETE FROM hub_notification_keywords WHERE business_id = ? AND user_id = ?;

-- name: InsertKeyword :exec
INSERT IGNORE INTO hub_notification_keywords (business_id, user_id, keyword) VALUES (?, ?, ?);

-- name: ListBusinessKeywords :many
SELECT user_id, keyword FROM hub_notification_keywords
WHERE business_id = ?
ORDER BY user_id, keyword
LIMIT 20000;

-- Important people.
-- name: ListImportantPeople :many
SELECT person_id FROM hub_notification_important_people
WHERE business_id = ? AND user_id = ?
ORDER BY person_id;

-- name: DeleteImportantPeople :exec
DELETE FROM hub_notification_important_people WHERE business_id = ? AND user_id = ?;

-- name: InsertImportantPerson :exec
INSERT IGNORE INTO hub_notification_important_people (business_id, user_id, person_id) VALUES (?, ?, ?);

-- name: IsImportantPerson :one
SELECT COUNT(*) FROM hub_notification_important_people
WHERE business_id = ? AND user_id = ? AND person_id = ?;
