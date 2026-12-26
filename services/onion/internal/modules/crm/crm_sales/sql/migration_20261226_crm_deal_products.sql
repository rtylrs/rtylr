-- Existing deals have no product list. The negotiated value remains authoritative.
SET @sql := IF(
    EXISTS (SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_deals' AND COLUMN_NAME = 'products'),
    'SELECT 1',
    'ALTER TABLE crm_deals ADD COLUMN products JSON DEFAULT NULL'
);
PREPARE crm_deal_products_step FROM @sql;
EXECUTE crm_deal_products_step;
DEALLOCATE PREPARE crm_deal_products_step;
