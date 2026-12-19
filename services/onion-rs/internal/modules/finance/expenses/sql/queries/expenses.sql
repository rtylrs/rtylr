-- name: ListExpenses :many
SELECT id, owner_id, business_id, category_id, description, amount, currency, expense_date, vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, created_at, updated_at, reference, source_type, source_id, review_status, original_amount, original_currency, exchange_rate, review_version, reviewed_by, reviewed_at, review_reason
FROM finance_expenses
WHERE business_id = ?
ORDER BY expense_date DESC, id DESC
LIMIT 500;

-- name: GetExpenseByID :one
SELECT id, owner_id, business_id, category_id, description, amount, currency, expense_date, vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, created_at, updated_at, reference, source_type, source_id, review_status, original_amount, original_currency, exchange_rate, review_version, reviewed_by, reviewed_at, review_reason
FROM finance_expenses
WHERE id = ? AND business_id = ?;

-- name: CreateExpense :execresult
INSERT INTO finance_expenses (owner_id, business_id, category_id, description, amount, currency, expense_date, vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending');

-- name: UpdateExpense :execresult
UPDATE finance_expenses SET category_id = ?, description = ?, amount = ?, currency = ?, expense_date = ?, vendor = ?, payment_method = ?, receipt_url = ?, is_tax_deductible = ?, tax_amount = ?, notes = ?
WHERE id = ? AND business_id = ? AND status <> 'approved';

-- name: DeleteExpense :execresult
-- An expense from the till is never deleted: the cash left the drawer, and
-- the Register entry it came from stays.
DELETE FROM finance_expenses WHERE id = ? AND business_id = ? AND status <> 'approved' AND source_type IS NULL;

-- name: CreateRegisterExpense :execresult
-- The unique key on the source keeps one expense per Register entry.
INSERT INTO finance_expenses (owner_id, business_id, category_id, description, amount, currency, expense_date, vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, reference, source_type, source_id, review_status, original_amount, original_currency, exchange_rate)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'cash', ?, FALSE, 0, NULL, ?, ?, ?, ?, 'pending', ?, ?, ?);

-- name: FillRegisterExpenseReceipt :execresult
-- A photo sent after the entry reaches its expense. One already there stays.
UPDATE finance_expenses SET receipt_url = sqlc.arg(receipt_url)
WHERE business_id = sqlc.arg(business_id) AND source_type = sqlc.arg(source_type) AND source_id = sqlc.arg(source_id)
  AND (receipt_url IS NULL OR receipt_url = '');

-- name: LockExpense :one
-- Holds the expense while a manager's review is checked and written, so two
-- reviews at the same moment run one after the other.
SELECT id, owner_id, business_id, category_id, description, amount, currency, expense_date, vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, created_at, updated_at, reference, source_type, source_id, review_status, original_amount, original_currency, exchange_rate, review_version, reviewed_by, reviewed_at, review_reason
FROM finance_expenses
WHERE id = ? AND business_id = ?
FOR UPDATE;

-- name: ReviewRegisterExpense :execresult
-- Writes a manager's review. The receipt photo is left alone: the till may
-- send it at the same moment. What was paid is never written here.
UPDATE finance_expenses
SET category_id = sqlc.arg(category_id),
    description = sqlc.arg(description),
    vendor = sqlc.arg(vendor),
    reference = sqlc.arg(reference),
    amount = sqlc.arg(amount),
    currency = sqlc.arg(currency),
    exchange_rate = sqlc.arg(exchange_rate),
    status = 'approved',
    review_status = 'approved',
    review_version = review_version + 1,
    reviewed_by = sqlc.arg(reviewed_by),
    reviewed_at = sqlc.arg(reviewed_at),
    review_reason = sqlc.arg(review_reason)
WHERE id = sqlc.arg(id)
  AND business_id = sqlc.arg(business_id)
  AND source_type = 'pos_register_entry'
  AND review_version = sqlc.arg(review_version);

-- name: UpdateExpenseStatus :execresult
UPDATE finance_expenses
SET status = sqlc.arg(status)
WHERE id = sqlc.arg(id)
  AND business_id = sqlc.arg(business_id)
  AND status = sqlc.arg(current_status);

-- name: ListExpenseCategories :many
SELECT id, owner_id, business_id, name, color, created_at
FROM finance_expense_categories
WHERE business_id = ?
ORDER BY name, id;

-- name: ListExpenseCategoriesPage :many
-- A page of the business's categories, for the POS Register's picker.
SELECT id, name, color
FROM finance_expense_categories
WHERE business_id = ?
ORDER BY name, id
LIMIT ? OFFSET ?;

-- name: GetExpenseCategoryByID :one
SELECT id, owner_id, business_id, name, color, created_at
FROM finance_expense_categories
WHERE id = ? AND business_id = ?;

-- The column collation is case-insensitive, so this matches "travel" to
-- "Travel". The oldest row wins when earlier duplicates already exist.
-- name: FindExpenseCategoryByName :one
SELECT id, owner_id, business_id, name, color, created_at
FROM finance_expense_categories
WHERE business_id = ? AND name = ?
ORDER BY id
LIMIT 1;

-- name: CreateExpenseCategory :execresult
INSERT INTO finance_expense_categories (owner_id, business_id, name, color, icon)
VALUES (?, ?, ?, ?, 'tag');

-- name: UpdateExpenseCategory :exec
UPDATE finance_expense_categories
SET name = ?, color = ?
WHERE id = ? AND business_id = ?;

-- name: CountExpensesInCategory :one
SELECT COUNT(*) FROM finance_expenses
WHERE business_id = ? AND category_id = ?;

-- name: DeleteExpenseCategory :execresult
DELETE FROM finance_expense_categories
WHERE id = ? AND business_id = ?;

-- name: SumExpensesByBusiness :one
SELECT COALESCE(SUM(amount), 0) AS total
FROM finance_expenses
WHERE business_id = ?;

-- name: CountExpensesByCategory :many
SELECT COALESCE(CAST(category_id AS CHAR), 'uncategorised') AS category_key, COUNT(*) AS cnt
FROM finance_expenses
WHERE business_id = ?
  AND created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH)
GROUP BY category_id;

-- name: ListExpensesPaginated :many
SELECT id, owner_id, business_id, category_id, description, amount, currency, expense_date, vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, created_at, updated_at, reference, source_type, source_id, review_status, original_amount, original_currency, exchange_rate, review_version, reviewed_by, reviewed_at, review_reason
FROM finance_expenses
WHERE business_id = ?
ORDER BY expense_date DESC, id DESC
LIMIT ? OFFSET ?;
