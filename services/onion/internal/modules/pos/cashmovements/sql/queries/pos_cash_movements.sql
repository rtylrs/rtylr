-- name: ListCashMovementsBySession :many
SELECT * FROM pos_cash_movements
WHERE business_id = ? AND session_id = ?
ORDER BY created_at DESC
LIMIT 200;

-- name: GetCashMovement :one
SELECT * FROM pos_cash_movements
WHERE business_id = ? AND id = ?;

-- name: GetCashMovementByClientEntryID :one
SELECT * FROM pos_cash_movements
WHERE business_id = ? AND client_entry_id = ?;

-- name: ListSwapLegs :many
-- The two legs of one currency swap.
SELECT * FROM pos_cash_movements
WHERE business_id = ? AND swap_key = ?
ORDER BY id
LIMIT 2;

-- name: GetLocationCurrency :one
SELECT COALESCE(currency, '') AS location_currency
FROM pos_locations
WHERE business_id = ? AND id = ?;

-- name: CreateCashMovement :execresult
INSERT INTO pos_cash_movements (
    business_id, branch_id, terminal_id, session_id, employee_id,
    recorded_by_user_id, pos_user_id, client_entry_id, swap_key, type, amount, currency,
    exchange_rate, server_exchange_rate, rate_flag, base_amount, base_currency, payment_method, category_id,
    from_place, from_place_id, to_place, to_place_id, customer_id,
    reference_number, receipt_name, attachment_url, description, reason, note, review_status,
    approved_by, occurred_at
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: AttachRegisterReceipt :execresult
-- Fills an empty receipt photo slot on a Register entry recorded at this
-- location. A photo already attached is never replaced.
UPDATE pos_cash_movements
SET attachment_url = sqlc.arg(attachment_url)
WHERE business_id = sqlc.arg(business_id)
  AND id = sqlc.arg(id)
  AND branch_id = sqlc.arg(branch_id)
  AND client_entry_id IS NOT NULL
  AND (attachment_url IS NULL OR attachment_url = '');

-- name: ListSafeBalances :many
-- The cash in one location's safe, per currency: everything moved into it
-- less everything moved out of it.
SELECT
    currency,
    CAST(
        COALESCE(SUM(CASE WHEN to_place = 'safe' AND to_place_id = sqlc.arg(location_id) THEN amount ELSE 0 END), 0)
        - COALESCE(SUM(CASE WHEN from_place = 'safe' AND from_place_id = sqlc.arg(location_id) THEN amount ELSE 0 END), 0)
        AS DECIMAL(19,3)
    ) AS balance
FROM pos_cash_movements
WHERE business_id = sqlc.arg(business_id)
  AND ((to_place = 'safe' AND to_place_id = sqlc.arg(location_id))
    OR (from_place = 'safe' AND from_place_id = sqlc.arg(location_id)))
GROUP BY currency
ORDER BY currency
LIMIT 50;

-- name: GetLocationNameForPosting :one
SELECT name
FROM pos_locations
WHERE business_id = ? AND id = ?;
