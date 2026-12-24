-- Invoice and customer payment money widens from decimal(10,2), which stops at
-- 99,999,999.99 and refuses lira invoices, to decimal(18,2). The scale stays,
-- so every stored amount and every reader keeps the same text. Changing the
-- type copies the table: reads go on, writes wait. Each table is copied once,
-- only while one of its columns is still narrower, and the copy gives up after
-- 10 seconds behind a long transaction instead of queueing every request.

SET SESSION lock_wait_timeout = 10;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_invoices'
          AND COLUMN_NAME IN ('subtotal','discount_value','discount_amount','tax_amount','total','amount_paid','amount_due')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE finance_invoices
        MODIFY COLUMN `subtotal` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `discount_value` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `discount_amount` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `tax_amount` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `amount_paid` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `amount_due` decimal(18,2) DEFAULT ''0.00'',
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE finance_money_precision_step FROM @sql;
EXECUTE finance_money_precision_step;
DEALLOCATE PREPARE finance_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_invoice_items'
          AND COLUMN_NAME IN ('unit_price','total') AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE finance_invoice_items
        MODIFY COLUMN `unit_price` decimal(18,2) NOT NULL,
        MODIFY COLUMN `total` decimal(18,2) NOT NULL,
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE finance_money_precision_step FROM @sql;
EXECUTE finance_money_precision_step;
DEALLOCATE PREPARE finance_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_payments'
          AND COLUMN_NAME = 'amount' AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE finance_payments MODIFY COLUMN `amount` decimal(18,2) NOT NULL, ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE finance_money_precision_step FROM @sql;
EXECUTE finance_money_precision_step;
DEALLOCATE PREPARE finance_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_customer_payments'
          AND COLUMN_NAME = 'amount' AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE finance_customer_payments MODIFY COLUMN `amount` decimal(18,2) NOT NULL, ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE finance_money_precision_step FROM @sql;
EXECUTE finance_money_precision_step;
DEALLOCATE PREPARE finance_money_precision_step;
