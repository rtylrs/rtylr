-- Finance lists, statements and the dashboard filter by business, but several of
-- these tables were only indexed by owner, or not by the status or date they are
-- filtered and sorted on, so reads scanned rows of every business.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_accounts' AND INDEX_NAME = 'idx_finance_accounts_business_type_code'
    ),
    'SELECT 1',
    'ALTER TABLE finance_accounts ADD INDEX idx_finance_accounts_business_type_code (business_id, type, code, name)'
);
PREPARE finance_business_idx_step FROM @sql;
EXECUTE finance_business_idx_step;
DEALLOCATE PREPARE finance_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_bank_feeds' AND INDEX_NAME = 'idx_finance_bank_feeds_business_occurred'
    ),
    'SELECT 1',
    'ALTER TABLE finance_bank_feeds ADD INDEX idx_finance_bank_feeds_business_occurred (business_id, occurred_at, id)'
);
PREPARE finance_business_idx_step FROM @sql;
EXECUTE finance_business_idx_step;
DEALLOCATE PREPARE finance_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_quotes' AND INDEX_NAME = 'idx_finance_quotes_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE finance_quotes ADD INDEX idx_finance_quotes_business_created (business_id, created_at, id)'
);
PREPARE finance_business_idx_step FROM @sql;
EXECUTE finance_business_idx_step;
DEALLOCATE PREPARE finance_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_recurring_invoices' AND INDEX_NAME = 'idx_finance_recurring_invoices_business_next'
    ),
    'SELECT 1',
    'ALTER TABLE finance_recurring_invoices ADD INDEX idx_finance_recurring_invoices_business_next (business_id, next_invoice_date, id)'
);
PREPARE finance_business_idx_step FROM @sql;
EXECUTE finance_business_idx_step;
DEALLOCATE PREPARE finance_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_payments' AND INDEX_NAME = 'idx_finance_payments_business_date'
    ),
    'SELECT 1',
    'ALTER TABLE finance_payments ADD INDEX idx_finance_payments_business_date (business_id, payment_date)'
);
PREPARE finance_business_idx_step FROM @sql;
EXECUTE finance_business_idx_step;
DEALLOCATE PREPARE finance_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_tax_config' AND INDEX_NAME = 'idx_finance_tax_config_business_default'
    ),
    'SELECT 1',
    'ALTER TABLE finance_tax_config ADD INDEX idx_finance_tax_config_business_default (business_id, is_default)'
);
PREPARE finance_business_idx_step FROM @sql;
EXECUTE finance_business_idx_step;
DEALLOCATE PREPARE finance_business_idx_step;
