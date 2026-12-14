-- Optional ERP warehouse link on each POS location so POS sales and refunds
-- deduct from and restore to the cafe's matching ERP warehouse.
--
-- Safe to re-run: the column and index are added only when missing.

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
