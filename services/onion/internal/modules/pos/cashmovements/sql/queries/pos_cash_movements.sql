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

-- name: GetReviewedRegisterEntry :one
-- What Finance shows of the entry behind a till expense. The cashier is named
-- by their row on the location's staff list, as in the POS History.
SELECT m.review_version, m.employee_id,
       COALESCE(l.name, '') AS location_name, COALESCE(u.name, '') AS cashier_name
FROM pos_cash_movements m
LEFT JOIN pos_locations l ON l.id = m.branch_id AND l.business_id = m.business_id
LEFT JOIN pos_users u ON u.business_id = m.business_id AND u.user_id = m.employee_id AND u.location_id = m.branch_id
WHERE m.business_id = ? AND m.id = ?;

-- name: ApplyRegisterExpenseReview :execresult
-- Takes Finance's review of a till expense, unless the entry has this one or a
-- later one already. The cash that was paid and the cashier's own words stay
-- as recorded. A review with no value or rate to give leaves them as they are.
UPDATE pos_cash_movements
SET base_amount = COALESCE(sqlc.narg(base_amount), base_amount),
    base_currency = COALESCE(sqlc.narg(base_currency), base_currency),
    exchange_rate = COALESCE(sqlc.narg(exchange_rate), exchange_rate),
    category_id = sqlc.narg(category_id),
    review_status = sqlc.arg(review_status),
    reviewed_by = sqlc.arg(reviewed_by),
    reviewed_at = sqlc.arg(reviewed_at),
    review_version = sqlc.arg(review_version)
WHERE business_id = sqlc.arg(business_id)
  AND id = sqlc.arg(id)
  AND type = 'expense'
  AND review_version < sqlc.arg(review_version);
