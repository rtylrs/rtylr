-- A supplier paid at the till becomes a Finance expense that names the
-- supplier, so it shows in that supplier's history; the free text vendor
-- stays for expenses entered without one. Suppliers can also be paid by Whish
-- or OMT, so the payment method takes both. They are appended to the end of
-- the list, which MySQL applies in place without copying the table.
-- Existing expenses name no supplier. Fresh databases get both from
-- finance/schema.sql, so this is a no-op there and can be run again.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_expenses' AND COLUMN_NAME = 'supplier_id'
    ),
    'SELECT 1',
    'ALTER TABLE finance_expenses ADD COLUMN `supplier_id` bigint DEFAULT NULL'
);
PREPARE expense_supplier_step FROM @sql;
EXECUTE expense_supplier_step;
DEALLOCATE PREPARE expense_supplier_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_expenses'
          AND INDEX_NAME = 'idx_finance_expenses_business_supplier'
    ),
    'SELECT 1',
    'ALTER TABLE finance_expenses ADD KEY `idx_finance_expenses_business_supplier` (`business_id`,`supplier_id`)'
);
PREPARE expense_supplier_step FROM @sql;
EXECUTE expense_supplier_step;
DEALLOCATE PREPARE expense_supplier_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_expenses' AND COLUMN_NAME = 'payment_method'
          AND COLUMN_TYPE NOT LIKE '%''whish''%'
    ),
    'ALTER TABLE finance_expenses MODIFY COLUMN `payment_method` enum(''cash'',''card'',''bank_transfer'',''other'',''whish'',''omt'') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT ''cash''',
    'SELECT 1'
);
PREPARE expense_supplier_step FROM @sql;
EXECUTE expense_supplier_step;
DEALLOCATE PREPARE expense_supplier_step;
