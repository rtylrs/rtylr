-- A deleted account's notifications go, in every business.
-- name: DeleteNotificationsForErasedUser :exec
DELETE FROM hub_notifications WHERE user_id = ?;
