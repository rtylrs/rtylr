-- Optional ERP warehouse link on each POS location so POS sales, refunds, and
-- branch stock screens share the cafe's matching ERP warehouse.
--
-- Safe to re-run: the column and index are added only when missing, and only
-- unlinked POS locations whose trimmed name uniquely matches one active ERP
-- warehouse of the same business are backfilled.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_locations' AND COLUMN_NAME = 'warehouse_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_locations ADD COLUMN warehouse_id BIGINT DEFAULT NULL AFTER business_id'
);
PREPARE pos_location_warehouse_step FROM @sql;
EXECUTE pos_location_warehouse_step;
DEALLOCATE PREPARE pos_location_warehouse_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_locations' AND INDEX_NAME = 'idx_pos_locations_business_warehouse'
    ),
    'SELECT 1',
    'ALTER TABLE pos_locations ADD INDEX idx_pos_locations_business_warehouse (business_id, warehouse_id)'
);
PREPARE pos_location_warehouse_step FROM @sql;
EXECUTE pos_location_warehouse_step;
DEALLOCATE PREPARE pos_location_warehouse_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.TABLES
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_warehouses'
    ),
    'UPDATE pos_locations l JOIN (SELECT business_id, LOWER(TRIM(name)) AS norm_name, MIN(id) AS warehouse_id FROM erp_warehouses WHERE COALESCE(is_active, 1) = 1 GROUP BY business_id, LOWER(TRIM(name)) HAVING COUNT(*) = 1) w ON w.business_id = l.business_id AND w.norm_name = LOWER(TRIM(l.name)) SET l.warehouse_id = w.warehouse_id WHERE l.warehouse_id IS NULL',
    'SELECT 1'
);
PREPARE pos_location_warehouse_step FROM @sql;
EXECUTE pos_location_warehouse_step;
DEALLOCATE PREPARE pos_location_warehouse_step;
