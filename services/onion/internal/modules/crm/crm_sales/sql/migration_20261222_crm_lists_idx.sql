-- CRM lists sort a business's rows by date, but these tables were only indexed
-- by business, so every page sorted the whole history. The email check on
-- customer create read every customer of the business.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_loyalty_transactions' AND INDEX_NAME = 'idx_crm_loyalty_tx_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE crm_loyalty_transactions ADD INDEX idx_crm_loyalty_tx_business_created (business_id, created_at)'
);
PREPARE crm_lists_idx_step FROM @sql;
EXECUTE crm_lists_idx_step;
DEALLOCATE PREPARE crm_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_loyalty_transactions' AND INDEX_NAME = 'idx_crm_loyalty_tx_business_customer'
    ),
    'SELECT 1',
    'ALTER TABLE crm_loyalty_transactions ADD INDEX idx_crm_loyalty_tx_business_customer (business_id, customer_id, created_at)'
);
PREPARE crm_lists_idx_step FROM @sql;
EXECUTE crm_lists_idx_step;
DEALLOCATE PREPARE crm_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_feedback' AND INDEX_NAME = 'idx_crm_feedback_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE crm_feedback ADD INDEX idx_crm_feedback_business_created (business_id, created_at)'
);
PREPARE crm_lists_idx_step FROM @sql;
EXECUTE crm_lists_idx_step;
DEALLOCATE PREPARE crm_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_campaigns' AND INDEX_NAME = 'idx_crm_campaigns_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE crm_campaigns ADD INDEX idx_crm_campaigns_business_created (business_id, created_at)'
);
PREPARE crm_lists_idx_step FROM @sql;
EXECUTE crm_lists_idx_step;
DEALLOCATE PREPARE crm_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_contracts' AND INDEX_NAME = 'idx_crm_contracts_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE crm_contracts ADD INDEX idx_crm_contracts_business_created (business_id, created_at)'
);
PREPARE crm_lists_idx_step FROM @sql;
EXECUTE crm_lists_idx_step;
DEALLOCATE PREPARE crm_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers' AND INDEX_NAME = 'idx_crm_customers_business_email'
    ),
    'SELECT 1',
    'ALTER TABLE crm_customers ADD INDEX idx_crm_customers_business_email (business_id, email)'
);
PREPARE crm_lists_idx_step FROM @sql;
EXECUTE crm_lists_idx_step;
DEALLOCATE PREPARE crm_lists_idx_step;
