-- name: ListSuppliers :many
SELECT id, owner_id, business_id, name, email, phone, address, city, country,
       tax_id, payment_terms, notes, is_active, created_at, updated_at
FROM erp_suppliers
WHERE business_id = ?
ORDER BY name ASC
LIMIT 200;

-- name: ListSuppliersPaginated :many
SELECT id, owner_id, business_id, name, email, phone, address, city, country,
       tax_id, payment_terms, notes, is_active, created_at, updated_at
FROM erp_suppliers
WHERE business_id = ?
ORDER BY name ASC
LIMIT ? OFFSET ?;

-- name: GetSupplierByID :one
SELECT id, owner_id, business_id, name, email, phone, address, city, country,
       tax_id, payment_terms, notes, is_active, created_at, updated_at
FROM erp_suppliers
WHERE business_id = ? AND id = ?
ORDER BY id ASC
LIMIT 1;

-- name: CountSuppliers :one
SELECT COUNT(*) FROM erp_suppliers WHERE business_id = ?;

-- name: CountActiveSuppliers :one
SELECT COUNT(*) FROM erp_suppliers WHERE business_id = ? AND is_active = 1;

-- name: CreateSupplier :execresult
INSERT INTO erp_suppliers
(owner_id, business_id, name, email, phone, address, city, country, tax_id, payment_terms, notes, is_active)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: UpdateSupplier :exec
UPDATE erp_suppliers
SET name = ?, email = ?, phone = ?, address = ?, city = ?, country = ?,
    tax_id = ?, payment_terms = ?, notes = ?, is_active = ?
WHERE business_id = ? AND id = ?;

-- name: DeleteSupplier :exec
DELETE FROM erp_suppliers WHERE business_id = ? AND id = ?;

-- name: SearchActiveSuppliersByName :many
-- The POS Register's supplier picker: active suppliers whose name contains the
-- typed text. The caller escapes LIKE wildcards in the pattern.
SELECT id, name, phone
FROM erp_suppliers
WHERE business_id = ? AND is_active = TRUE AND name LIKE ?
ORDER BY name ASC, id ASC
LIMIT ? OFFSET ?;

-- name: FindActiveSupplierByName :one
-- The column's collation ignores case, so "Dairy Co" finds "dairy co".
SELECT id, name, phone
FROM erp_suppliers
WHERE business_id = ? AND is_active = TRUE AND name = ?
ORDER BY id ASC
LIMIT 1;
