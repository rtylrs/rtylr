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
INSERT INTO business_exchange_rates (business_id, code, manual_rate, manual_rate_by, manual_rate_at)
VALUES (?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE
  manual_rate = VALUES(manual_rate),
  manual_rate_by = VALUES(manual_rate_by),
  manual_rate_at = VALUES(manual_rate_at);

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
