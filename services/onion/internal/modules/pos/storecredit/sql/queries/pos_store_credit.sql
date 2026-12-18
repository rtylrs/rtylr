-- name: EnsureCreditBalance :exec
-- Makes sure the customer has a balance row in this currency, so it can be
-- locked before anything changes it.
INSERT INTO pos_store_credit (business_id, customer_id, currency, balance)
VALUES (?, ?, ?, 0)
ON DUPLICATE KEY UPDATE id = id;

-- name: LockCreditBalance :one
SELECT balance FROM pos_store_credit
WHERE business_id = ? AND customer_id = ? AND currency = ?
FOR UPDATE;

-- name: SetCreditBalance :exec
UPDATE pos_store_credit SET balance = ?
WHERE business_id = ? AND customer_id = ? AND currency = ?;

-- name: CreateCreditTransaction :execresult
INSERT INTO pos_store_credit_transactions
  (business_id, customer_id, order_id, type, currency, amount, balance_after,
   client_ref, register_entry_id, location_id, reverses_id, created_by, note)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: GetCreditTransaction :one
SELECT id, business_id, customer_id, order_id, type, currency, amount, balance_after,
       client_ref, register_entry_id, location_id, reverses_id, created_by, note, created_at
FROM pos_store_credit_transactions
WHERE business_id = ? AND id = ?;

-- name: GetCreditTransactionByClientRef :one
SELECT id, business_id, customer_id, order_id, type, currency, amount, balance_after,
       client_ref, register_entry_id, location_id, reverses_id, created_by, note, created_at
FROM pos_store_credit_transactions
WHERE business_id = ? AND client_ref = ?;

-- name: GetCreditReversalOf :one
SELECT id FROM pos_store_credit_transactions
WHERE business_id = ? AND reverses_id = ?;

-- name: ListCreditBalances :many
SELECT currency, balance, updated_at FROM pos_store_credit
WHERE business_id = ? AND customer_id = ?
ORDER BY currency
LIMIT 50;

-- name: ListCreditTransactions :many
SELECT id, business_id, customer_id, order_id, type, currency, amount, balance_after,
       client_ref, register_entry_id, location_id, reverses_id, created_by, note, created_at
FROM pos_store_credit_transactions
WHERE business_id = ? AND customer_id = ?
ORDER BY id DESC
LIMIT ? OFFSET ?;

-- name: ListStatementCredit :many
-- A customer's store credit changes in a period, for their statement. A
-- change the till recorded is dated by its Register entry, so one taken
-- offline counts on the day the money changed hands.
SELECT t.id, t.type, t.currency, t.amount, t.client_ref, t.order_id, t.created_at,
       COALESCE(m.occurred_at, t.created_at) AS happened_at,
       COALESCE(m.type, '') AS entry_type, COALESCE(m.payment_method, '') AS entry_method
FROM pos_store_credit_transactions t
LEFT JOIN pos_cash_movements m ON m.id = t.register_entry_id AND m.business_id = t.business_id
WHERE t.business_id = sqlc.arg(business_id) AND t.customer_id = sqlc.arg(customer_id)
  AND COALESCE(m.occurred_at, t.created_at) >= sqlc.arg(from_time)
  AND COALESCE(m.occurred_at, t.created_at) < sqlc.arg(end_time)
ORDER BY happened_at, t.id
LIMIT ?;

-- name: SumStatementCredit :many
-- A customer's store credit before a statement's first day and in all, per
-- currency.
SELECT t.currency,
       CAST(COALESCE(SUM(CASE WHEN COALESCE(m.occurred_at, t.created_at) < sqlc.arg(from_time) THEN t.amount ELSE 0 END), 0) AS DECIMAL(19,3)) AS credit_before,
       CAST(COALESCE(SUM(t.amount), 0) AS DECIMAL(19,3)) AS credit
FROM pos_store_credit_transactions t
LEFT JOIN pos_cash_movements m ON m.id = t.register_entry_id AND m.business_id = t.business_id
WHERE t.business_id = sqlc.arg(business_id) AND t.customer_id = sqlc.arg(customer_id)
GROUP BY t.currency;

-- name: ListStatementOrderNumbers :many
SELECT id, order_number FROM pos_orders
WHERE business_id = sqlc.arg(business_id) AND id IN (sqlc.slice(order_ids))
LIMIT 1000;
