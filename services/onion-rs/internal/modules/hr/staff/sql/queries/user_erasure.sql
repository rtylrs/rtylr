-- A deleted account's staff records stay for HR history, unlinked from the
-- account, in every business.
-- name: UnlinkStaffFromErasedUser :exec
UPDATE hr_staff SET user_id = NULL WHERE user_id = ?;
