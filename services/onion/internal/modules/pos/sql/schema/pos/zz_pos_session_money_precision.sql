-- Session totals, order payments and refunds widen from decimal(10,2), which
-- stops at 99,999,999.99 so a lira drawer above it could not close, to
-- decimal(18,2). The scale stays, so every stored amount and every reader keeps
-- the same text. Changing the type copies the table: reads go on, writes wait.
-- Each table is copied once, only while one of its columns is still narrower,
-- and the copy gives up after 10 seconds behind a long transaction.
-- pos_orders and pos_order_items follow in their own release.

SET SESSION lock_wait_timeout = 10;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_sessions'
          AND COLUMN_NAME IN ('opening_cash','closing_cash','expected_cash','cash_difference','total_sales','total_cash_sales','total_card_sales','total_online_sales','total_refunds')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE pos_sessions
        MODIFY COLUMN `opening_cash` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `closing_cash` decimal(18,2) DEFAULT NULL,
        MODIFY COLUMN `expected_cash` decimal(18,2) DEFAULT NULL,
        MODIFY COLUMN `cash_difference` decimal(18,2) DEFAULT NULL,
        MODIFY COLUMN `total_sales` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total_cash_sales` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total_card_sales` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total_online_sales` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total_refunds` decimal(18,2) DEFAULT ''0.00'',
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE pos_money_precision_step FROM @sql;
EXECUTE pos_money_precision_step;
DEALLOCATE PREPARE pos_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_order_payments'
          AND COLUMN_NAME IN ('amount')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE pos_order_payments
        MODIFY COLUMN `amount` decimal(18,2) NOT NULL,
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE pos_money_precision_step FROM @sql;
EXECUTE pos_money_precision_step;
DEALLOCATE PREPARE pos_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_refunds'
          AND COLUMN_NAME IN ('amount')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE pos_refunds
        MODIFY COLUMN `amount` decimal(18,2) NOT NULL,
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE pos_money_precision_step FROM @sql;
EXECUTE pos_money_precision_step;
DEALLOCATE PREPARE pos_money_precision_step;
