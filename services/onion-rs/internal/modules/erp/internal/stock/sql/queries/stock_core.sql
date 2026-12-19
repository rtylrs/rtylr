-- ERP rows carry the business ID in owner_id as well as business_id, so every
-- owner_id parameter here is a business ID. Lookups match both columns, so a
-- row written under an owner's user ID can never match a business that shares
-- that number.

-- name: GetDefaultWarehouseLocationID :one
SELECT id FROM stock_locations
 WHERE owner_id = ? AND business_id = ? AND kind = 'warehouse' AND source_table = 'native' AND source_id = 0
 LIMIT 1;

-- name: InsertDefaultWarehouseLocation :exec
INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
 VALUES (?, ?, 'warehouse', 'native', 0, 'Default Warehouse', TRUE, TRUE)
 ON DUPLICATE KEY UPDATE business_id = VALUES(business_id);

-- name: GetPOSBranchLocationID :one
SELECT id FROM stock_locations
 WHERE owner_id = ? AND business_id = ? AND source_table = 'pos_locations' AND source_id = ? LIMIT 1;

-- name: InsertPOSBranchLocation :exec
INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
 VALUES (?, ?, 'pos_branch', 'pos_locations', ?, 'POS Branch', FALSE, TRUE)
 ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), source_id = VALUES(source_id);

-- name: GetWarehouseBusinessID :one
SELECT business_id FROM erp_warehouses WHERE id = ?;

-- name: GetWarehouseLocationID :one
SELECT id FROM stock_locations
 WHERE owner_id = ? AND business_id = ? AND source_table = 'erp_warehouses' AND source_id = ? LIMIT 1;

-- name: InsertWarehouseLocation :exec
INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
 SELECT ?, ?, 'warehouse', 'erp_warehouses', w.id, w.name, FALSE, COALESCE(w.is_active, 1) FROM erp_warehouses w WHERE w.id = ?
 ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), name = VALUES(name), is_active = VALUES(is_active);

-- name: EnsureStockLevelRow :exec
INSERT INTO stock_levels (owner_id, business_id, location_id, product_id, on_hand)
 VALUES (?, ?, ?, ?, 0) ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), on_hand = on_hand;

-- name: LockStockLevelOnHand :one
SELECT on_hand FROM stock_levels
 WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ? FOR UPDATE;

-- name: UpdateStockLevelOnHand :exec
UPDATE stock_levels SET on_hand = ?
 WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ?;

-- name: InsertStockLedgerEntry :execresult
INSERT INTO stock_ledger
 (owner_id, business_id, location_id, product_id, entry_type, quantity_change, quantity_before, quantity_after,
  reference_id, reference_type, transfer_group, channel, note, employee_id, created_by)
 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: SyncProductStockScalar :exec
UPDATE erp_products SET stock_quantity = stock_quantity + ?
 WHERE business_id = ? AND id = ?;

-- The default warehouse chosen in ERP Settings, only when it is an active
-- warehouse of this business. The column defaults to 1 for every business, an
-- id that belongs to whichever business made warehouse 1, so it is never
-- trusted on its own.
-- name: GetSettingsDefaultWarehouseID :one
SELECT w.id FROM erp_business_settings s
 JOIN erp_warehouses w ON w.id = s.default_warehouse_id AND w.business_id = s.business_id
 WHERE s.business_id = ? AND COALESCE(w.is_active, 1) = 1
 LIMIT 1;

-- name: FindActiveWarehouseIDsByName :many
-- At most two rows: enough to confirm a unique active warehouse match by name.
SELECT id FROM erp_warehouses
 WHERE business_id = sqlc.arg(business_id) AND COALESCE(is_active, 1) = 1 AND LOWER(TRIM(name)) = LOWER(TRIM(sqlc.arg(name)))
 ORDER BY id
 LIMIT 2;

-- name: ListActiveWarehouseIDs :many
-- At most two rows: enough to detect a single-warehouse business.
SELECT id FROM erp_warehouses
 WHERE business_id = ? AND COALESCE(is_active, 1) = 1
 ORDER BY id
 LIMIT 2;
