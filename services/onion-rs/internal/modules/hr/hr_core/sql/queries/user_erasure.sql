-- A deleted account's employee records stay for HR history, unlinked from
-- the account, in every business.
-- name: UnlinkEmployeesFromErasedUser :exec
UPDATE hr_employees SET user_id = NULL WHERE user_id = ?;
