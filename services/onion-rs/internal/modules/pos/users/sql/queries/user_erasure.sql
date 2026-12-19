-- A deleted account's POS roster rows stay for order history, switched off.
-- name: DeactivatePOSUsersForErasedUser :exec
UPDATE pos_users SET is_active = FALSE WHERE user_id = ?;
