-- name: ListAcceptedCurrencies :many
-- A business accepts at most the ISO 4217 cash currencies (about 160), so the
-- limit never cuts a real list short.
SELECT code, minor_units
FROM business_currencies
WHERE business_id = ? AND removed_at IS NULL
ORDER BY position, id
LIMIT 200;

-- name: GetAcceptedCurrency :one
SELECT code, minor_units
FROM business_currencies
WHERE business_id = ? AND code = ? AND removed_at IS NULL;

-- name: NextCurrencyPosition :one
SELECT CAST(COALESCE(MAX(position), 0) + 1 AS SIGNED) AS next_position
FROM business_currencies
WHERE business_id = ?;

-- name: AcceptCurrency :exec
-- A currency still accepted keeps its place; a removed one comes back at the
-- end. removed_at is assigned last because MySQL applies these in order.
INSERT INTO business_currencies (business_id, code, minor_units, position, created_by)
VALUES (?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE
  position = IF(removed_at IS NULL, position, VALUES(position)),
  minor_units = IF(removed_at IS NULL, minor_units, VALUES(minor_units)),
  removed_at = NULL;

-- name: RemoveAcceptedCurrency :execrows
UPDATE business_currencies
SET removed_at = CURRENT_TIMESTAMP
WHERE business_id = ? AND code = ? AND removed_at IS NULL;

-- name: ListBusinessesAcceptingCurrencies :many
-- For the daily rate refresh, which runs for every business: the next page of
-- businesses that accept at least one currency besides their base, by id.
SELECT DISTINCT business_id
FROM business_currencies
WHERE removed_at IS NULL AND business_id > ?
ORDER BY business_id
LIMIT ?;

-- name: GetRegisterRateGapPercent :one
SELECT register_rate_gap_percent
FROM business_currency_settings
WHERE business_id = ?;
