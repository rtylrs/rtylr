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

-- name: GetLocationCurrency :one
SELECT COALESCE(l.currency, '') AS location_currency, COALESCE(b.currency, '') AS business_currency
FROM pos_locations l
LEFT JOIN businesses b ON b.id = l.business_id
WHERE l.business_id = ? AND l.id = ?;

-- name: CreateCashMovement :execresult
INSERT INTO pos_cash_movements (
    business_id, branch_id, terminal_id, session_id, employee_id,
    recorded_by_user_id, client_entry_id, type, amount, currency,
    exchange_rate, base_amount, base_currency, payment_method,
    reference_number, receipt_name, description, reason, review_status,
    approved_by, occurred_at
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);
