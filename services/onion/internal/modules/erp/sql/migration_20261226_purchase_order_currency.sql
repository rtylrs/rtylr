-- Existing costs are already in business currency. One atomic ALTER keeps the pair together.
SET SESSION lock_wait_timeout = 30;
SET @sql := IF(
    EXISTS (SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
            WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_purchase_orders' AND COLUMN_NAME = 'currency'),
    'SELECT 1',
    'ALTER TABLE erp_purchase_orders ADD COLUMN currency CHAR(3) NULL, ADD COLUMN exchange_rate DECIMAL(24,10) NOT NULL DEFAULT 1, ALGORITHM=INSTANT'
);
PREPARE po_currency_step FROM @sql;
EXECUTE po_currency_step;
DEALLOCATE PREPARE po_currency_step;
