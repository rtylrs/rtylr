-- Store categories, payment methods, shipping methods, sites and themes are listed per
-- business in a fixed order, but were only indexed by owner, so each list read and
-- sorted the rows of every business.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'store_categories' AND INDEX_NAME = 'idx_store_categories_business_sort'
    ),
    'SELECT 1',
    'ALTER TABLE store_categories ADD INDEX idx_store_categories_business_sort (business_id, sort_order)'
);
PREPARE store_business_idx_step FROM @sql;
EXECUTE store_business_idx_step;
DEALLOCATE PREPARE store_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'store_payment_methods' AND INDEX_NAME = 'idx_store_payment_methods_business_provider'
    ),
    'SELECT 1',
    'ALTER TABLE store_payment_methods ADD INDEX idx_store_payment_methods_business_provider (business_id, provider)'
);
PREPARE store_business_idx_step FROM @sql;
EXECUTE store_business_idx_step;
DEALLOCATE PREPARE store_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'store_shipping_methods' AND INDEX_NAME = 'idx_store_shipping_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE store_shipping_methods ADD INDEX idx_store_shipping_business_name (business_id, name)'
);
PREPARE store_business_idx_step FROM @sql;
EXECUTE store_business_idx_step;
DEALLOCATE PREPARE store_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'store_sites' AND INDEX_NAME = 'idx_store_sites_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE store_sites ADD INDEX idx_store_sites_business_name (business_id, name)'
);
PREPARE store_business_idx_step FROM @sql;
EXECUTE store_business_idx_step;
DEALLOCATE PREPARE store_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'store_themes' AND INDEX_NAME = 'idx_store_themes_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE store_themes ADD INDEX idx_store_themes_business_name (business_id, name)'
);
PREPARE store_business_idx_step FROM @sql;
EXECUTE store_business_idx_step;
DEALLOCATE PREPARE store_business_idx_step;
