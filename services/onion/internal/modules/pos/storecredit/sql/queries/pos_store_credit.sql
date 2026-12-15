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
