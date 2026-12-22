-- Brands, price lists, suppliers and variants are listed by name within a business,
-- but no index covered that, so each page read and sorted every row of the business
-- (or, for brands and price lists, of every business).
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_brands' AND INDEX_NAME = 'idx_erp_brands_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE erp_brands ADD INDEX idx_erp_brands_business_name (business_id, name)'
);
PREPARE erp_catalog_name_idx_step FROM @sql;
EXECUTE erp_catalog_name_idx_step;
DEALLOCATE PREPARE erp_catalog_name_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_price_lists' AND INDEX_NAME = 'idx_erp_price_lists_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE erp_price_lists ADD INDEX idx_erp_price_lists_business_name (business_id, name)'
);
PREPARE erp_catalog_name_idx_step FROM @sql;
EXECUTE erp_catalog_name_idx_step;
DEALLOCATE PREPARE erp_catalog_name_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_suppliers' AND INDEX_NAME = 'idx_erp_suppliers_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE erp_suppliers ADD INDEX idx_erp_suppliers_business_name (business_id, name)'
);
PREPARE erp_catalog_name_idx_step FROM @sql;
EXECUTE erp_catalog_name_idx_step;
DEALLOCATE PREPARE erp_catalog_name_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_product_variants' AND INDEX_NAME = 'idx_erp_variants_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE erp_product_variants ADD INDEX idx_erp_variants_business_name (business_id, name)'
);
PREPARE erp_catalog_name_idx_step FROM @sql;
EXECUTE erp_catalog_name_idx_step;
DEALLOCATE PREPARE erp_catalog_name_idx_step;
