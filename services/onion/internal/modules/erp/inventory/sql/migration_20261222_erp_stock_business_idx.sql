-- Stock take and transfer lines had no index on their parent, so reading or
-- updating one document's lines scanned, and locked, every line in the table.
-- The stock lists filter by business but were not indexed by it.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_stock_take_items' AND INDEX_NAME = 'idx_erp_stock_take_items_take_product'
    ),
    'SELECT 1',
    'ALTER TABLE erp_stock_take_items ADD INDEX idx_erp_stock_take_items_take_product (stock_take_id, product_id)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_stock_transfer_items' AND INDEX_NAME = 'idx_erp_stock_transfer_items_transfer_product'
    ),
    'SELECT 1',
    'ALTER TABLE erp_stock_transfer_items ADD INDEX idx_erp_stock_transfer_items_transfer_product (transfer_id, product_id)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_stock_takes' AND INDEX_NAME = 'idx_erp_stock_takes_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE erp_stock_takes ADD INDEX idx_erp_stock_takes_business_created (business_id, created_at, id)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_stock_transfers' AND INDEX_NAME = 'idx_erp_stock_transfers_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE erp_stock_transfers ADD INDEX idx_erp_stock_transfers_business_created (business_id, created_at, id)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_warehouses' AND INDEX_NAME = 'idx_erp_warehouses_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE erp_warehouses ADD INDEX idx_erp_warehouses_business_name (business_id, name)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'stock_locations' AND INDEX_NAME = 'idx_stock_locations_business'
    ),
    'SELECT 1',
    'ALTER TABLE stock_locations ADD INDEX idx_stock_locations_business (business_id)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'stock_levels' AND INDEX_NAME = 'idx_stock_levels_business_location_product'
    ),
    'SELECT 1',
    'ALTER TABLE stock_levels ADD INDEX idx_stock_levels_business_location_product (business_id, location_id, product_id)'
);
PREPARE erp_stock_business_idx_step FROM @sql;
EXECUTE erp_stock_business_idx_step;
DEALLOCATE PREPARE erp_stock_business_idx_step;
