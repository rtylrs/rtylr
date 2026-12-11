-- cross-schema write to inventory — record inventory movement in the shared inventory ledger.
-- name: InsertInventoryTransaction :execresult
INSERT INTO erp_inventory_transactions
(owner_id, business_id, product_id, type, quantity_change, quantity_before, quantity_after, notes)
VALUES (?, ?, ?, ?, ?, ?, ?, ?);

-- cross-schema read from products — build the inventory report from catalog product data.
-- name: GetInventoryReport :many
SELECT id, business_id, name, sku, unit, stock_quantity, low_stock_threshold,
       reorder_quantity, cost_price, sale_price,
       CAST(stock_quantity * cost_price AS DECIMAL(18,4)) AS stock_value,
       CASE WHEN low_stock_threshold IS NOT NULL AND stock_quantity <= low_stock_threshold THEN 1 ELSE 0 END AS is_low_stock
FROM erp_products
WHERE business_id = ? AND track_inventory = TRUE AND is_active = TRUE
ORDER BY name ASC, id ASC
LIMIT ? OFFSET ?;

-- name: GetInventoryReportSummary :one
SELECT COUNT(*) AS total,
       COALESCE(SUM(CAST(stock_quantity * cost_price AS DECIMAL(18,4))), 0) AS total_value
FROM erp_products
WHERE business_id = ? AND track_inventory = TRUE AND is_active = TRUE;

-- cross-schema read from products — project catalog products that have crossed their low-stock threshold.
-- name: GetLowStockProducts :many
SELECT id, business_id, name, sku, unit, stock_quantity, low_stock_threshold,
       reorder_quantity, cost_price, sale_price,
       CAST(stock_quantity * cost_price AS DECIMAL(18,4)) AS stock_value,
       1 AS is_low_stock
FROM erp_products
WHERE business_id = ? AND track_inventory = TRUE AND is_active = TRUE
  AND low_stock_threshold IS NOT NULL
  AND stock_quantity <= low_stock_threshold
ORDER BY stock_quantity ASC, id ASC
LIMIT ? OFFSET ?;

-- name: CountLowStockProducts :one
SELECT COUNT(*) AS total
FROM erp_products
WHERE business_id = ? AND track_inventory = TRUE AND is_active = TRUE
  AND low_stock_threshold IS NOT NULL
  AND stock_quantity <= low_stock_threshold;

-- cross-schema read from stock_core and products — combine warehouse balances, cost layers, and catalog metadata for valuation.
-- name: GetValuation :many
SELECT
    COALESCE(c.name, 'Uncategorized') AS category_name,
    l.name AS warehouse_name,
    COUNT(DISTINCT p.id) AS total_items,
    SUM(COALESCE(cl.total_cost, 0)) AS total_value,
    SUM(COALESCE(cl.total_cost, 0)) AS total_cost
FROM stock_levels sl
JOIN stock_locations l
  ON l.id = sl.location_id AND l.owner_id = sl.owner_id AND l.is_active = TRUE
JOIN erp_products p
  ON p.id = sl.product_id AND p.business_id = sl.business_id
LEFT JOIN erp_categories c ON c.id = p.category_id AND c.business_id = p.business_id
LEFT JOIN (
    SELECT owner_id, business_id, product_id, location_id,
           SUM(quantity_remaining * unit_cost) AS total_cost
    FROM inventory_cost_layers
    WHERE inventory_cost_layers.business_id = ?
      AND quantity_remaining > 0
    GROUP BY owner_id, business_id, product_id, location_id
) cl ON cl.owner_id = sl.owner_id
    AND cl.business_id = sl.business_id
    AND cl.product_id = sl.product_id
    AND cl.location_id = sl.location_id
WHERE sl.business_id = ? AND p.is_active = TRUE AND p.track_inventory = TRUE
  AND sl.on_hand > 0
GROUP BY c.name, l.name
ORDER BY total_value DESC, category_name ASC, warehouse_name ASC
LIMIT ? OFFSET ?;

-- name: GetValuationSummary :one
SELECT COUNT(*) AS total,
       COALESCE(SUM(total_value), 0) AS total_value
FROM (
    SELECT c.name AS category_name,
           l.name AS warehouse_name,
           SUM(COALESCE(cl.total_cost, 0)) AS total_value
    FROM stock_levels sl
    JOIN stock_locations l
      ON l.id = sl.location_id AND l.owner_id = sl.owner_id AND l.is_active = TRUE
    JOIN erp_products p
      ON p.id = sl.product_id AND p.business_id = sl.business_id
    LEFT JOIN erp_categories c ON c.id = p.category_id AND c.business_id = p.business_id
    LEFT JOIN (
        SELECT owner_id, business_id, product_id, location_id,
               SUM(quantity_remaining * unit_cost) AS total_cost
        FROM inventory_cost_layers
        WHERE inventory_cost_layers.business_id = ?
          AND quantity_remaining > 0
        GROUP BY owner_id, business_id, product_id, location_id
    ) cl ON cl.owner_id = sl.owner_id
        AND cl.business_id = sl.business_id
        AND cl.product_id = sl.product_id
        AND cl.location_id = sl.location_id
    WHERE sl.business_id = ? AND p.is_active = TRUE AND p.track_inventory = TRUE
      AND sl.on_hand > 0
    GROUP BY c.name, l.name
) AS valuation_groups;

-- name: ListActiveWarehouseIDs :many
-- At most two rows: enough to tell "exactly one warehouse" from "several".
SELECT id FROM erp_warehouses
WHERE business_id = ? AND is_active = 1
ORDER BY id
LIMIT 2;

-- name: WarehouseBelongsToBusiness :one
SELECT COUNT(*) FROM erp_warehouses WHERE id = ? AND business_id = ?;

-- name: ListStockLevelsForProducts :many
-- Stock in a location whose warehouse no longer exists is reported with a
-- NULL warehouse_id, the same as the native default location.
SELECT sl.product_id,
       l.kind AS location_kind,
       w.id AS warehouse_id,
       COALESCE(w.name, l.name) AS location_name,
       sl.on_hand
FROM stock_levels sl
JOIN stock_locations l ON l.id = sl.location_id AND l.business_id = sl.business_id
LEFT JOIN erp_warehouses w
       ON l.source_table = 'erp_warehouses' AND w.id = l.source_id AND w.business_id = sl.business_id
WHERE sl.business_id = sqlc.arg(business_id)
  AND sl.owner_id = sqlc.arg(business_id)
  AND sl.product_id IN (sqlc.slice('product_ids'))
  AND sl.on_hand <> 0
ORDER BY sl.product_id, location_name, l.id;
