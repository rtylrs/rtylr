-- name: GetInvoiceByID :one
SELECT id, owner_id, business_id, invoice_number, client_name, client_email, client_address, client_tax_id, customer_id, project_id, created_by, overdue_notice_stage,
       status, issue_date, due_date, paid_date, reporting_date, currency, subtotal, discount_type,
       discount_value, discount_amount, tax_rate, tax_amount, total, amount_paid, amount_due,
       notes, terms, source_type, source_id, created_at, updated_at
FROM finance_invoices
WHERE id = ? AND business_id = ?;

-- name: GetInvoiceStatusForUpdate :one
SELECT status
FROM finance_invoices
WHERE id = ? AND business_id = ?
FOR UPDATE;

-- name: GetInvoiceByIDForUpdate :one
SELECT id, owner_id, business_id, invoice_number, client_name, client_email, client_address, client_tax_id, customer_id, project_id, created_by, overdue_notice_stage,
       status, issue_date, due_date, paid_date, reporting_date, currency, subtotal, discount_type,
       discount_value, discount_amount, tax_rate, tax_amount, total, amount_paid, amount_due,
       notes, terms, source_type, source_id, created_at, updated_at
FROM finance_invoices
WHERE id = ? AND business_id = ?
FOR UPDATE;

-- name: CreateInvoice :execresult
INSERT INTO finance_invoices
  (owner_id, business_id, invoice_number, client_name, client_email, client_address, client_tax_id, customer_id,
   project_id, created_by, status, issue_date, due_date, currency, subtotal, discount_type, discount_value,
   discount_amount, tax_rate, tax_amount, total, amount_paid, amount_due, notes, terms, source_type, source_id)
VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?);

-- name: UpdateInvoice :exec
UPDATE finance_invoices SET
  client_name = ?, client_email = ?, client_address = ?, client_tax_id = ?, customer_id = ?,
  project_id = ?, issue_date = ?, due_date = ?, currency = ?, subtotal = ?, discount_type = ?,
  discount_value = ?, discount_amount = ?, tax_rate = ?, tax_amount = ?,
  total = ?, amount_due = ?, notes = ?, terms = ?
WHERE id = ? AND business_id = ? AND status = 'draft';

-- name: SetInvoiceProject :exec
-- Re-tags an invoice with a Work project; NULL clears the tag. Only
-- project_id and updated_at change: totals, status and items are never
-- written here. The repository locks the row and checks the status first; the
-- status guard repeats that check so a direct caller cannot re-tag a
-- cancelled or void invoice either.
UPDATE finance_invoices
SET project_id = ?, updated_at = CURRENT_TIMESTAMP
WHERE id = ? AND business_id = ? AND status NOT IN ('cancelled', 'void');

-- name: UpdateInvoiceStatus :execresult
-- Status-only write. "paid" and "partial" are derived from finance_payments and
-- are rejected in the application and repository layers: writing either
-- without a payment would report collected money that does not exist.
UPDATE finance_invoices
SET status = ?
WHERE id = ? AND business_id = ?
  AND status NOT IN ('paid', 'partial', 'void', 'cancelled');

-- name: UpdateInvoicePaymentTotalsWithPaidDate :exec
UPDATE finance_invoices SET amount_paid = ?, amount_due = ?, status = ?, paid_date = ? WHERE id = ? AND business_id = ?;

-- name: UpdateInvoicePaymentTotals :exec
UPDATE finance_invoices SET amount_paid = ?, amount_due = ?, status = ? WHERE id = ? AND business_id = ?;

-- name: DeleteInvoice :exec
DELETE FROM finance_invoices WHERE id = ? AND business_id = ? AND status = 'draft';

-- name: CountInvoicesByStatus :many
SELECT status, COUNT(*) AS cnt
FROM finance_invoices
WHERE business_id = ?
  AND created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH)
GROUP BY status;

-- name: ListOverdueInvoices :many
SELECT id, owner_id, business_id, invoice_number, client_name, client_email, client_address, client_tax_id, customer_id, project_id, created_by, overdue_notice_stage,
       status, issue_date, due_date, paid_date, reporting_date, currency, subtotal, discount_type,
       discount_value, discount_amount, tax_rate, tax_amount, total, amount_paid, amount_due,
       notes, terms, source_type, source_id, created_at, updated_at
FROM finance_invoices
WHERE business_id = ?
  AND status NOT IN ('paid', 'void', 'draft')
  AND due_date < ?
ORDER BY due_date ASC, id ASC
LIMIT ? OFFSET ?;

-- name: CountOverdueInvoices :one
SELECT COUNT(*)
FROM finance_invoices
WHERE business_id = ?
  AND status NOT IN ('paid', 'void', 'draft')
  AND due_date < ?;

-- name: GetInvoiceItems :many
SELECT id, invoice_id, description, quantity, unit, unit_price, tax_rate, discount_pct, total, sort_order
FROM finance_invoice_items
WHERE invoice_id = ?
ORDER BY sort_order ASC, id ASC
LIMIT 500;

-- name: DeleteInvoiceItems :exec
DELETE FROM finance_invoice_items WHERE invoice_id = ?;

-- name: CreatePayment :execresult
INSERT INTO finance_payments
  (owner_id, business_id, invoice_id, amount, currency, payment_date, method, reference, notes)
VALUES (?,?,?,?,?,?,?,?,?);

-- name: GetPaymentsByInvoice :many
SELECT id, owner_id, business_id, invoice_id, amount, currency, payment_date, method, reference, notes, created_at
FROM finance_payments
WHERE invoice_id = ?
ORDER BY payment_date ASC, id ASC
LIMIT 500;

-- name: GetPaymentByReference :one
SELECT id, owner_id, business_id, invoice_id, amount, currency, payment_date, method, reference, notes, created_at
FROM finance_payments
WHERE business_id = ? AND invoice_id = ? AND reference = ?;

-- cross-schema read from expenses — include tenant expenses in invoice reporting.

-- cross-schema read from expenses — count tenant expenses for invoice reporting.

-- cross-schema read from expenses — resolve an expense referenced by invoice reporting.
-- name: GetExpenseByID :one
SELECT id, owner_id, business_id, category_id, description, amount, currency, expense_date, vendor,
       payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, created_at, updated_at,
       reference, source_type, source_id, review_status, original_amount, original_currency, exchange_rate
FROM finance_expenses
WHERE id = ? AND business_id = ?;

-- cross-schema write to expenses — create expense data exposed by invoice flows.
-- name: CreateExpense :execresult
INSERT INTO finance_expenses
  (owner_id, business_id, category_id, description, amount, currency, expense_date, vendor,
   payment_method, receipt_url, is_tax_deductible, tax_amount, notes)
VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?);

-- cross-schema write to expenses — update expense data exposed by invoice flows.
-- name: UpdateExpense :exec
UPDATE finance_expenses SET
  category_id = ?, description = ?, amount = ?, currency = ?, expense_date = ?,
  vendor = ?, payment_method = ?, receipt_url = ?, is_tax_deductible = ?,
  tax_amount = ?, notes = ?
WHERE id = ? AND business_id = ?;

-- cross-schema write to expenses — remove expense data exposed by invoice flows.
-- name: DeleteExpense :exec
DELETE FROM finance_expenses WHERE id = ? AND business_id = ?;

-- cross-schema read from expenses — expose expense categories for invoice forms.
-- name: ListExpenseCategories :many
SELECT id, owner_id, business_id, name, color, icon, created_at
FROM finance_expense_categories
WHERE business_id = ?
ORDER BY name ASC
LIMIT 200;

-- cross-schema write to expenses — persist an invoice-form expense category.
-- name: CreateExpenseCategory :execresult
INSERT INTO finance_expense_categories (owner_id, business_id, name, color, icon)
VALUES (?,?,?,?,?);

-- cross-schema read from tax — expose tax configurations for invoice forms.
-- name: ListTaxConfigs :many
SELECT id, owner_id, business_id, name, rate, type, is_default, is_active, created_at
FROM finance_tax_config
WHERE business_id = ?
ORDER BY is_default DESC, name ASC
LIMIT 200;

-- cross-schema write to tax — persist an invoice-form tax configuration.
-- name: CreateTaxConfig :execresult
INSERT INTO finance_tax_config (owner_id, business_id, name, rate, type, is_default, is_active)
VALUES (?,?,?,?,?,?,?);

-- name: SumPaidInvoices :one
SELECT COALESCE(SUM(total),0) FROM finance_invoices WHERE business_id = ? AND status = 'paid' AND paid_date BETWEEN ? AND ?;

-- cross-schema read from expenses — include expense totals in invoice reporting.
-- name: SumExpenses :one
SELECT COALESCE(SUM(amount),0) FROM finance_expenses WHERE business_id = ? AND status = 'approved' AND expense_date BETWEEN ? AND ?;

-- name: SumTotalReceivable :one
SELECT COALESCE(SUM(amount_due),0) FROM finance_invoices WHERE business_id = ? AND status IN ('sent','viewed','partial','overdue');

-- name: SumOverdueAmount :one
-- Overdue is a date-derived state: the normal send flow stores status='sent'
-- and no scheduler changes it to 'overdue'. Keep this in step with the
-- due-date-based overdue invoice list and count only open receivables.
SELECT COALESCE(SUM(amount_due),0)
FROM finance_invoices
WHERE business_id = ?
  AND status IN ('sent', 'viewed', 'partial', 'overdue')
  AND due_date < CURRENT_DATE
  AND amount_due > 0;

-- name: SumTaxCollected :one
SELECT COALESCE(SUM(tax_amount),0) FROM finance_invoices WHERE business_id = ? AND status = 'paid' AND paid_date BETWEEN ? AND ?;

-- cross-schema read from expenses — calculate deductible expense tax in reporting.
-- name: SumTaxOwed :one
SELECT COALESCE(SUM(tax_amount),0) FROM finance_expenses WHERE business_id = ? AND status = 'approved' AND is_tax_deductible = TRUE AND expense_date BETWEEN ? AND ?;

-- name: ListInvoicesByCustomer :many
-- Customer-filtered page backing crm.sales-style per-customer views; the
-- index idx_finance_invoices_business_customer serves it.
SELECT id, owner_id, business_id, invoice_number, client_name, client_email, client_address, client_tax_id, customer_id, project_id, created_by, overdue_notice_stage,
       status, issue_date, due_date, paid_date, reporting_date, currency, subtotal, discount_type,
       discount_value, discount_amount, tax_rate, tax_amount, total, amount_paid, amount_due,
       notes, terms, source_type, source_id, created_at, updated_at
FROM finance_invoices
WHERE business_id = ? AND customer_id = ?
ORDER BY created_at DESC, id DESC
LIMIT ? OFFSET ?;

-- name: CountInvoicesByCustomer :one
SELECT COUNT(*) FROM finance_invoices WHERE business_id = ? AND customer_id = ?;

-- cross-schema read from expenses — reports count approved expenses only, so
-- the ones still awaiting approval are reported beside the totals instead.
-- name: SumPendingExpenses :one
SELECT COALESCE(SUM(amount),0) AS total, COUNT(*) AS expense_count
FROM finance_expenses
WHERE business_id = ? AND status = 'pending' AND expense_date BETWEEN ? AND ?;

-- cross-schema read from expenses — split the period's approved expenses by category.
-- name: SumExpensesByCategory :many
SELECT e.category_id, COALESCE(c.name, '') AS name, COALESCE(c.color, '') AS color, COALESCE(SUM(e.amount),0) AS total
FROM finance_expenses e
LEFT JOIN finance_expense_categories c ON c.id = e.category_id AND c.business_id = e.business_id
WHERE e.business_id = ? AND e.status = 'approved' AND e.expense_date BETWEEN ? AND ?
GROUP BY e.category_id, c.name, c.color
ORDER BY total DESC;

-- name: MonthlyPaidInvoiceTotals :many
SELECT DATE_FORMAT(paid_date, '%Y-%m') AS month, COALESCE(SUM(total),0) AS total
FROM finance_invoices
WHERE business_id = ? AND status = 'paid' AND paid_date BETWEEN ? AND ?
GROUP BY DATE_FORMAT(paid_date, '%Y-%m');

-- cross-schema read from expenses — monthly approved expense totals for the dashboard chart.
-- name: MonthlyExpenseTotals :many
SELECT DATE_FORMAT(expense_date, '%Y-%m') AS month, COALESCE(SUM(amount),0) AS total
FROM finance_expenses
WHERE business_id = ? AND status = 'approved' AND expense_date BETWEEN ? AND ?
GROUP BY DATE_FORMAT(expense_date, '%Y-%m');

-- cross-schema read from expenses — latest expenses for the dashboard activity list.
-- name: ListRecentExpenses :many
SELECT id, description, amount, expense_date, status
FROM finance_expenses
WHERE business_id = ? AND status <> 'rejected'
ORDER BY expense_date DESC, id DESC
LIMIT ?;

-- name: ListRecentPaidInvoices :many
SELECT id, invoice_number, client_name, total, paid_date
FROM finance_invoices
WHERE business_id = ? AND status = 'paid' AND paid_date IS NOT NULL
ORDER BY paid_date DESC, id DESC
LIMIT ?;

-- name: ListOverdueNoticeCandidates :many
-- Open invoices whose due date fell within the last few weeks and that have
-- not had every overdue notice yet, across businesses, for the daily job.
SELECT id, business_id, invoice_number, client_name, currency, amount_due, due_date, created_by, overdue_notice_stage
FROM finance_invoices
WHERE status IN ('sent', 'viewed', 'partial', 'overdue')
  AND amount_due > 0
  AND due_date BETWEEN sqlc.arg('oldest') AND sqlc.arg('newest')
  AND overdue_notice_stage < sqlc.arg('last_stage')
ORDER BY business_id, id
LIMIT 1000;

-- name: ClaimOverdueNotice :execresult
-- Records that a notice stage went out; only one run can claim it. The
-- invoice's own updated_at is left alone, since nobody edited it.
UPDATE finance_invoices
SET overdue_notice_stage = sqlc.arg('stage'), updated_at = updated_at
WHERE id = sqlc.arg('id') AND business_id = sqlc.arg('business_id') AND overdue_notice_stage < sqlc.arg('stage');

-- name: ListRegisterOpenInvoices :many
-- The POS Register's open invoices for one customer: sent and still owing,
-- oldest due first, with only what the cashier needs to take a payment.
SELECT id, invoice_number, amount_due, COALESCE(currency, 'USD') AS currency, due_date, status
FROM finance_invoices
WHERE business_id = ?
  AND customer_id = ?
  AND status IN ('sent', 'viewed', 'partial', 'overdue')
  AND amount_due > 0
ORDER BY due_date ASC, id ASC
LIMIT ? OFFSET ?;

-- name: GetInvoiceIDBySource :one
-- The invoice another module's record created, such as a POS order put on a
-- customer's account.
SELECT id FROM finance_invoices
WHERE business_id = ? AND source_type = ? AND source_id = ?;

-- name: LockCustomerPayments :one
-- Locks the customer's first invoice before a till payment is applied. Every
-- payment for the customer takes the same row, so two attempts at one payment
-- run one after the other and the second finds the first's reference.
SELECT id FROM finance_invoices
WHERE business_id = ? AND customer_id = ?
ORDER BY id
LIMIT 1
FOR UPDATE;

-- name: GetCustomerPaymentByReference :one
-- The till payment recorded under a reference, locked while its retry is
-- checked against it.
SELECT customer_id, amount, currency, method
FROM finance_customer_payments
WHERE business_id = ? AND reference = ?
FOR UPDATE;

-- name: CreateCustomerPayment :exec
INSERT INTO finance_customer_payments (business_id, customer_id, reference, amount, currency, method)
VALUES (?, ?, ?, ?, ?, ?);

-- name: ListPaymentsByReference :many
-- Every invoice payment one till payment made, in the order it made them,
-- with the customer of the invoice each one paid.
SELECT p.id, p.owner_id, p.business_id, p.invoice_id, p.amount, p.currency, p.payment_date, p.method, p.reference, p.notes, p.created_at,
       i.customer_id AS invoice_customer_id
FROM finance_payments p
JOIN finance_invoices i ON i.id = p.invoice_id AND i.business_id = p.business_id
WHERE p.business_id = ? AND p.reference = ?
ORDER BY p.id
LIMIT 500;

-- name: ListCustomerOpenInvoicesForPayment :many
-- A customer's open invoices in one currency, oldest due first, as the
-- invoices a till payment settles when the customer picked none.
SELECT id, amount_due
FROM finance_invoices
WHERE business_id = ?
  AND customer_id = ?
  AND COALESCE(currency, 'USD') = ?
  AND status IN ('sent', 'viewed', 'partial', 'overdue')
  AND amount_due > 0
ORDER BY due_date ASC, id ASC
LIMIT 500;

-- name: ListCustomerAccountCharges :many
-- What a customer was charged in a period, for their statement. An invoice
-- Finance still collects, the statuses SumTotalReceivable counts, is charged
-- in full. One closed any other way is charged only what it received, so it
-- owes nothing and its payments stay on the statement; one that received
-- nothing is left out. The payments are added up here because amount_paid was
-- once saved apart from them, and an old invoice can have the two differ.
SELECT i.id, i.invoice_number, i.issue_date, COALESCE(i.currency, 'USD') AS currency, i.status,
       CAST(CASE WHEN i.status IN ('sent', 'viewed', 'partial', 'overdue') THEN COALESCE(i.total, 0)
                 ELSE COALESCE((SELECT SUM(p.amount) FROM finance_payments p
                                WHERE p.invoice_id = i.id AND p.business_id = i.business_id), 0)
            END AS DECIMAL(19,2)) AS charged,
       i.source_type, i.source_id, i.created_at
FROM finance_invoices i
WHERE i.business_id = sqlc.arg(business_id) AND i.customer_id = sqlc.arg(customer_id)
  AND i.status <> 'draft'
  AND i.issue_date >= sqlc.arg(from_date) AND i.issue_date <= sqlc.arg(to_date)
HAVING charged <> 0
ORDER BY i.issue_date, i.id
LIMIT ?;

-- name: ListCustomerAccountPayments :many
-- What a customer paid on those invoices in a period. A payment settles its
-- invoice in the invoice's currency, so that is the currency it is listed in.
SELECT p.id, p.reference, p.method, p.payment_date, p.amount,
       COALESCE(i.currency, 'USD') AS currency, i.invoice_number, p.created_at
FROM finance_payments p
JOIN finance_invoices i ON i.id = p.invoice_id AND i.business_id = p.business_id
WHERE p.business_id = sqlc.arg(business_id) AND i.customer_id = sqlc.arg(customer_id)
  AND i.status <> 'draft'
  AND p.payment_date >= sqlc.arg(from_date) AND p.payment_date <= sqlc.arg(to_date)
ORDER BY p.payment_date, p.id
LIMIT ?;

-- name: SumCustomerAccountCharges :many
-- What a customer was charged before a statement's first day and in all, per
-- currency, by the rule of ListCustomerAccountCharges, and what Finance still
-- collects from them.
SELECT currency,
       CAST(COALESCE(SUM(CASE WHEN issue_date < sqlc.arg(before_date) THEN charged ELSE 0 END), 0) AS DECIMAL(19,2)) AS charged_before,
       CAST(COALESCE(SUM(charged), 0) AS DECIMAL(19,2)) AS charged,
       CAST(COALESCE(SUM(due), 0) AS DECIMAL(19,2)) AS due
FROM (
  SELECT COALESCE(i.currency, 'USD') AS currency, i.issue_date,
         CASE WHEN i.status IN ('sent', 'viewed', 'partial', 'overdue') THEN COALESCE(i.total, 0)
              ELSE COALESCE((SELECT SUM(p.amount) FROM finance_payments p
                             WHERE p.invoice_id = i.id AND p.business_id = i.business_id), 0)
         END AS charged,
         CASE WHEN i.status IN ('sent', 'viewed', 'partial', 'overdue') THEN COALESCE(i.amount_due, 0) ELSE 0 END AS due
  FROM finance_invoices i
  WHERE i.business_id = sqlc.arg(business_id) AND i.customer_id = sqlc.arg(customer_id)
    AND i.status <> 'draft'
) account
GROUP BY currency;

-- name: SumCustomerAccountPayments :many
-- What a customer paid before a statement's first day and in all, per
-- currency.
SELECT COALESCE(i.currency, 'USD') AS currency,
       CAST(COALESCE(SUM(CASE WHEN p.payment_date < sqlc.arg(before_date) THEN p.amount ELSE 0 END), 0) AS DECIMAL(19,2)) AS paid_before,
       CAST(COALESCE(SUM(p.amount), 0) AS DECIMAL(19,2)) AS paid
FROM finance_payments p
JOIN finance_invoices i ON i.id = p.invoice_id AND i.business_id = p.business_id
WHERE p.business_id = sqlc.arg(business_id) AND i.customer_id = sqlc.arg(customer_id)
  AND i.status <> 'draft'
GROUP BY COALESCE(i.currency, 'USD');
