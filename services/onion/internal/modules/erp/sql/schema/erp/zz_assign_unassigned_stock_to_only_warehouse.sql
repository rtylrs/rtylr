-- Manual ERP adjustments used to land in a hidden native "Default Warehouse"
-- location that no warehouse list shows. For a business with exactly one
-- warehouse that stock can only mean that warehouse, so move it there with a
-- transfer pair in the ledger. Businesses with several warehouses or none are
-- left alone: the Inventory screen reports their stock as not assigned to a
-- warehouse until someone moves it deliberately.
--
-- Safe to re-run: only positive unassigned quantities move, the default level
-- is zeroed in the same pass, and the ledger's unique reference key ignores a
-- repeated entry.

DROP TEMPORARY TABLE IF EXISTS tmp_unassigned_stock_moves;

CREATE TEMPORARY TABLE tmp_unassigned_stock_moves AS
SELECT d.business_id,
       d.id AS default_location_id,
       w.id AS warehouse_id,
       w.name AS warehouse_name,
       sl.product_id,
       sl.on_hand AS quantity
FROM stock_locations d
JOIN stock_levels sl
  ON sl.location_id = d.id AND sl.business_id = d.business_id AND sl.owner_id = d.owner_id
JOIN erp_warehouses w
  ON w.business_id = d.business_id AND w.is_active = 1
WHERE d.source_table = 'native'
  AND d.source_id = 0
  AND d.owner_id = d.business_id
  AND d.business_id > 0
  AND sl.on_hand > 0
  AND (SELECT COUNT(*) FROM erp_warehouses all_w WHERE all_w.business_id = d.business_id) = 1;

INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
SELECT DISTINCT m.business_id, m.business_id, 'warehouse', 'erp_warehouses', m.warehouse_id, m.warehouse_name, FALSE, TRUE
FROM tmp_unassigned_stock_moves m
ON DUPLICATE KEY UPDATE business_id = VALUES(business_id);

INSERT IGNORE INTO stock_ledger
  (owner_id, business_id, location_id, product_id, entry_type, quantity_change, quantity_before, quantity_after,
   reference_id, reference_type, channel, note)
SELECT m.business_id, m.business_id, m.default_location_id, m.product_id, 'transfer_out',
       -m.quantity, m.quantity, 0,
       m.default_location_id, 'unassigned_stock_backfill', 'erp',
       'Moved unassigned stock to the only warehouse'
FROM tmp_unassigned_stock_moves m;

INSERT IGNORE INTO stock_ledger
  (owner_id, business_id, location_id, product_id, entry_type, quantity_change, quantity_before, quantity_after,
   reference_id, reference_type, channel, note)
SELECT m.business_id, m.business_id, wl.id, m.product_id, 'transfer_in',
       m.quantity, COALESCE(lvl.on_hand, 0), COALESCE(lvl.on_hand, 0) + m.quantity,
       m.default_location_id, 'unassigned_stock_backfill', 'erp',
       'Moved unassigned stock to the only warehouse'
FROM tmp_unassigned_stock_moves m
JOIN stock_locations wl
  ON wl.owner_id = m.business_id AND wl.source_table = 'erp_warehouses' AND wl.source_id = m.warehouse_id
LEFT JOIN stock_levels lvl
  ON lvl.owner_id = m.business_id AND lvl.location_id = wl.id AND lvl.product_id = m.product_id;

INSERT INTO stock_levels (owner_id, business_id, location_id, product_id, on_hand)
SELECT m.business_id, m.business_id, wl.id, m.product_id, m.quantity
FROM tmp_unassigned_stock_moves m
JOIN stock_locations wl
  ON wl.owner_id = m.business_id AND wl.source_table = 'erp_warehouses' AND wl.source_id = m.warehouse_id
ON DUPLICATE KEY UPDATE on_hand = on_hand + VALUES(on_hand);

UPDATE stock_levels sl
JOIN tmp_unassigned_stock_moves m
  ON m.default_location_id = sl.location_id AND m.product_id = sl.product_id AND m.business_id = sl.business_id
SET sl.on_hand = 0;

DROP TEMPORARY TABLE IF EXISTS tmp_unassigned_stock_moves;
