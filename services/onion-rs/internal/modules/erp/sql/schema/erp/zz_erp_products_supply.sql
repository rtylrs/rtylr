-- Marks a product the business buys and uses but does not sell, such as cups
-- or cleaning supplies (see the CREATE in schema.sql). The POS selling menu
-- leaves supplies out, and the Register's purchase step lists them first.
-- Every step is guarded so a stopped run can be retried.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_products'
          AND COLUMN_NAME = 'is_supply'
    ),
    'SELECT 1',
    'ALTER TABLE erp_products ADD COLUMN `is_supply` tinyint(1) NOT NULL DEFAULT ''0'' AFTER `lead_time_days`'
);
PREPARE supply_step FROM @sql;
EXECUTE supply_step;
DEALLOCATE PREPARE supply_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_products'
          AND INDEX_NAME = 'idx_erp_products_business_supply_name'
    ),
    'SELECT 1',
    'ALTER TABLE erp_products ADD KEY `idx_erp_products_business_supply_name` (`business_id`,`is_active`,`is_supply` DESC,`name`,`id`)'
);
PREPARE supply_step FROM @sql;
EXECUTE supply_step;
DEALLOCATE PREPARE supply_step;
