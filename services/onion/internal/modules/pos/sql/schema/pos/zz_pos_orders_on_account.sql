-- A POS order can be put on a customer's account: the sale is closed at the
-- till and the customer owes it, so no money reaches the drawer. Finance holds
-- what is owed as an invoice for that customer (finance_invoices.source_type
-- 'pos_order'). Guarded so running it again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_orders'
          AND COLUMN_NAME = 'payment_method' AND COLUMN_TYPE NOT LIKE '%on_account%'
    ),
    'ALTER TABLE pos_orders MODIFY COLUMN `payment_method` enum(''cash'',''card'',''online'',''split'',''on_account'') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT ''cash''',
    'SELECT 1'
);
PREPARE pos_on_account_step FROM @sql;
EXECUTE pos_on_account_step;
DEALLOCATE PREPARE pos_on_account_step;
