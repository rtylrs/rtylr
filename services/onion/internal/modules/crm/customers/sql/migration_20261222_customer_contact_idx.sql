-- Checkout, menu and guest contacts are matched to a customer by email, then phone.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers' AND INDEX_NAME = 'idx_crm_customers_business_email'
    ),
    'SELECT 1',
    'ALTER TABLE crm_customers ADD INDEX idx_crm_customers_business_email (business_id, email)'
);
PREPARE customer_contact_idx_step FROM @sql;
EXECUTE customer_contact_idx_step;
DEALLOCATE PREPARE customer_contact_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers' AND INDEX_NAME = 'idx_crm_customers_business_phone'
    ),
    'SELECT 1',
    'ALTER TABLE crm_customers ADD INDEX idx_crm_customers_business_phone (business_id, phone)'
);
PREPARE customer_contact_idx_step FROM @sql;
EXECUTE customer_contact_idx_step;
DEALLOCATE PREPARE customer_contact_idx_step;
