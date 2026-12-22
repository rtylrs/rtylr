-- Support lists sort a business's rows by date, but these tables had no index
-- for it, so every page sorted the whole history.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'support_tickets' AND INDEX_NAME = 'idx_support_tickets_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE support_tickets ADD INDEX idx_support_tickets_business_created (business_id, created_at)'
);
PREPARE support_lists_idx_step FROM @sql;
EXECUTE support_lists_idx_step;
DEALLOCATE PREPARE support_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'support_tickets' AND INDEX_NAME = 'idx_support_tickets_business_status_created'
    ),
    'SELECT 1',
    'ALTER TABLE support_tickets ADD INDEX idx_support_tickets_business_status_created (business_id, status, created_at)'
);
PREPARE support_lists_idx_step FROM @sql;
EXECUTE support_lists_idx_step;
DEALLOCATE PREPARE support_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'support_customers' AND INDEX_NAME = 'idx_support_customers_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE support_customers ADD INDEX idx_support_customers_business_created (business_id, created_at)'
);
PREPARE support_lists_idx_step FROM @sql;
EXECUTE support_lists_idx_step;
DEALLOCATE PREPARE support_lists_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'support_articles' AND INDEX_NAME = 'idx_support_articles_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE support_articles ADD INDEX idx_support_articles_business_created (business_id, created_at)'
);
PREPARE support_lists_idx_step FROM @sql;
EXECUTE support_lists_idx_step;
DEALLOCATE PREPARE support_lists_idx_step;
