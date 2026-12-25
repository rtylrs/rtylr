-- Indexes for the lead filter lists, which read every lead once per list to find the few values
-- in use, and for the CRM dashboard, which read every customer to count them and find the top ten.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_leads' AND INDEX_NAME = 'idx_crm_leads_biz_source'
    ),
    'SELECT 1',
    'ALTER TABLE crm_leads ADD INDEX idx_crm_leads_biz_source (business_id, source)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_leads' AND INDEX_NAME = 'idx_crm_leads_biz_industry'
    ),
    'SELECT 1',
    'ALTER TABLE crm_leads ADD INDEX idx_crm_leads_biz_industry (business_id, industry)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_leads' AND INDEX_NAME = 'idx_crm_leads_biz_size'
    ),
    'SELECT 1',
    'ALTER TABLE crm_leads ADD INDEX idx_crm_leads_biz_size (business_id, size)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_leads' AND INDEX_NAME = 'idx_crm_leads_biz_country'
    ),
    'SELECT 1',
    'ALTER TABLE crm_leads ADD INDEX idx_crm_leads_biz_country (business_id, country)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_leads' AND INDEX_NAME = 'idx_crm_leads_biz_city'
    ),
    'SELECT 1',
    'ALTER TABLE crm_leads ADD INDEX idx_crm_leads_biz_city (business_id, city)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers' AND INDEX_NAME = 'idx_crm_customers_business_active_spent'
    ),
    'SELECT 1',
    'ALTER TABLE crm_customers ADD INDEX idx_crm_customers_business_active_spent (business_id, is_active, total_spent)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers' AND INDEX_NAME = 'idx_crm_customers_business_active_points'
    ),
    'SELECT 1',
    'ALTER TABLE crm_customers ADD INDEX idx_crm_customers_business_active_points (business_id, is_active, loyalty_points)'
);
PREPARE crm_list_idx_step FROM @sql;
EXECUTE crm_list_idx_step;
DEALLOCATE PREPARE crm_list_idx_step;
