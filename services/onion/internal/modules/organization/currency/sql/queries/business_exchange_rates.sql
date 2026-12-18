-- name: ListExchangeRates :many
-- One row per accepted currency at most, so the limit never cuts a real list.
SELECT code, auto_rate, auto_rate_at, manual_rate, manual_rate_at
FROM business_exchange_rates
WHERE business_id = ?
LIMIT 200;

-- name: GetExchangeRateForUpdate :one
SELECT code, auto_rate, auto_rate_at, manual_rate, manual_rate_at
FROM business_exchange_rates
WHERE business_id = ? AND code = ?
FOR UPDATE;

-- name: SetManualExchangeRate :exec
-- The row already exists: EnsureExchangeRate created it before the lock.
UPDATE business_exchange_rates
SET manual_rate = ?, manual_rate_by = ?, manual_rate_at = ?
WHERE business_id = ? AND code = ?;

-- name: ClearManualExchangeRate :execrows
UPDATE business_exchange_rates
SET manual_rate = NULL, manual_rate_by = NULL, manual_rate_at = NULL
WHERE business_id = ? AND code = ? AND manual_rate IS NOT NULL;

-- name: InsertExchangeRateChange :exec
INSERT INTO business_exchange_rate_changes (business_id, code, previous_rate, rate, source, changed_by, changed_at)
VALUES (?, ?, ?, ?, ?, ?, ?);

-- name: ListExchangeRateChanges :many
SELECT id, previous_rate, rate, source, changed_by, changed_at
FROM business_exchange_rate_changes
WHERE business_id = ? AND code = ? AND id < ?
ORDER BY id DESC
LIMIT ?;

-- name: EnsureExchangeRate :exec
-- Creates the business's row for a currency if it is missing, so the locking
-- read that follows always locks a real row and never a gap.
INSERT INTO business_exchange_rates (business_id, code)
VALUES (?, ?)
ON DUPLICATE KEY UPDATE id = id;

-- name: ResetExchangeRate :exec
-- Forgets both rates when a business stops accepting a currency, so adding it
-- back starts with no rate rather than an old one.
UPDATE business_exchange_rates
SET auto_rate = NULL, auto_rate_at = NULL, manual_rate = NULL, manual_rate_by = NULL, manual_rate_at = NULL
WHERE business_id = ? AND code = ?;

-- name: LockAcceptedCurrency :one
-- Locks the business's row for a currency, so a rate change and a removal of
-- the currency cannot interleave. Returns 1 while the currency is accepted.
SELECT CAST(removed_at IS NULL AS SIGNED) AS accepted
FROM business_currencies
WHERE business_id = ? AND code = ?
FOR UPDATE;

-- name: SetAutoExchangeRate :exec
UPDATE business_exchange_rates
SET auto_rate = ?, auto_rate_at = ?
WHERE business_id = ? AND code = ?;
