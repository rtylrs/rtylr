-- An invoice can be created by another module from one of its records: a POS
-- order put on a customer's account is source_type 'pos_order' with the
-- order's id. The unique key makes that creation idempotent, so a retry or a
-- second delivery of the same fact finds the invoice already there. Invoices
-- made in Finance leave both NULL. Guarded so running it again changes nothing.

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_invoices' AND COLUMN_NAME = 'source_type'
    ),
    'ALTER TABLE finance_invoices ADD COLUMN `source_type` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL, ADD COLUMN `source_id` bigint DEFAULT NULL',
    'SELECT 1'
);
PREPARE finance_invoice_source_step FROM @sql;
EXECUTE finance_invoice_source_step;
DEALLOCATE PREPARE finance_invoice_source_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_invoices'
          AND INDEX_NAME = 'uq_finance_invoices_business_source'
    ),
    'ALTER TABLE finance_invoices ADD UNIQUE KEY `uq_finance_invoices_business_source` (`business_id`,`source_type`,`source_id`)',
    'SELECT 1'
);
PREPARE finance_invoice_source_step FROM @sql;
EXECUTE finance_invoice_source_step;
DEALLOCATE PREPARE finance_invoice_source_step;
