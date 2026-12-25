-- Order and order line money, and what a customer has spent, widen from
-- decimal(10,2), which refuses a lira sale above 99,999,999.99, to
-- decimal(18,2). The scale stays, so every stored amount and every reader
-- keeps the same text. Changing the type copies the table: reads go on, but no
-- till can save a sale until its copy ends, so release this at a quiet hour.
-- Each table is copied once, only while one of its columns is still narrower,
-- and the copy gives up after 10 seconds behind a long transaction.
-- Customers go first: a menu order commits before its customer total is added,
-- so wide orders with a narrow customer total would lose that total.

SET SESSION lock_wait_timeout = 10;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers'
          AND COLUMN_NAME IN ('total_spent')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE crm_customers
        MODIFY COLUMN `total_spent` decimal(18,2) DEFAULT ''0.00'',
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE pos_order_money_precision_step FROM @sql;
EXECUTE pos_order_money_precision_step;
DEALLOCATE PREPARE pos_order_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_orders'
          AND COLUMN_NAME IN ('subtotal','discount_amount','tax_amount','total','amount_paid','change_due','cash_amount','tip_amount')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE pos_orders
        MODIFY COLUMN `subtotal` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `discount_amount` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `tax_amount` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `amount_paid` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `change_due` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `cash_amount` decimal(18,2) DEFAULT NULL,
        MODIFY COLUMN `tip_amount` decimal(18,2) DEFAULT ''0.00'',
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE pos_order_money_precision_step FROM @sql;
EXECUTE pos_order_money_precision_step;
DEALLOCATE PREPARE pos_order_money_precision_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_order_items'
          AND COLUMN_NAME IN ('unit_price','discount_amount','total')
          AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE pos_order_items
        MODIFY COLUMN `unit_price` decimal(18,2) NOT NULL,
        MODIFY COLUMN `discount_amount` decimal(18,2) DEFAULT ''0.00'',
        MODIFY COLUMN `total` decimal(18,2) NOT NULL,
        ALGORITHM=COPY, LOCK=SHARED',
    'SELECT 1'
);
PREPARE pos_order_money_precision_step FROM @sql;
EXECUTE pos_order_money_precision_step;
DEALLOCATE PREPARE pos_order_money_precision_step;
