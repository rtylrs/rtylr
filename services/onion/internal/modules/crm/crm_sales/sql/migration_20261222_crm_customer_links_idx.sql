-- Merging or deleting a customer updates every CRM table that points at them.
-- These tables had no index on the customer, so each change read and locked all
-- of the business's rows.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_leads' AND INDEX_NAME = 'idx_crm_leads_biz_customer'
    ),
    'SELECT 1',
    'ALTER TABLE crm_leads ADD INDEX idx_crm_leads_biz_customer (business_id, customer_id)'
);
PREPARE crm_customer_links_idx_step FROM @sql;
EXECUTE crm_customer_links_idx_step;
DEALLOCATE PREPARE crm_customer_links_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_touchpoints' AND INDEX_NAME = 'idx_crm_touchpoints_biz_customer'
    ),
    'SELECT 1',
    'ALTER TABLE crm_touchpoints ADD INDEX idx_crm_touchpoints_biz_customer (business_id, customer_id)'
);
PREPARE crm_customer_links_idx_step FROM @sql;
EXECUTE crm_customer_links_idx_step;
DEALLOCATE PREPARE crm_customer_links_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_contracts' AND INDEX_NAME = 'idx_crm_contracts_biz_customer'
    ),
    'SELECT 1',
    'ALTER TABLE crm_contracts ADD INDEX idx_crm_contracts_biz_customer (business_id, customer_id)'
);
PREPARE crm_customer_links_idx_step FROM @sql;
EXECUTE crm_customer_links_idx_step;
DEALLOCATE PREPARE crm_customer_links_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_contacts' AND INDEX_NAME = 'idx_crm_contacts_biz_customer'
    ),
    'SELECT 1',
    'ALTER TABLE crm_contacts ADD INDEX idx_crm_contacts_biz_customer (business_id, customer_id)'
);
PREPARE crm_customer_links_idx_step FROM @sql;
EXECUTE crm_customer_links_idx_step;
DEALLOCATE PREPARE crm_customer_links_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_feedback' AND INDEX_NAME = 'idx_crm_feedback_biz_customer'
    ),
    'SELECT 1',
    'ALTER TABLE crm_feedback ADD INDEX idx_crm_feedback_biz_customer (business_id, customer_id)'
);
PREPARE crm_customer_links_idx_step FROM @sql;
EXECUTE crm_customer_links_idx_step;
DEALLOCATE PREPARE crm_customer_links_idx_step;
