-- The part of a refund that was handed back in cash, so the close counts the
-- cash that left the drawer instead of guessing from how the order was paid.
--
-- Safe to re-run: the column is added only when missing. Refunds recorded
-- before it existed, or sent without it, keep NULL: how much of them was cash
-- is unknown, and the close counts them as it always did. Waiting behind a long
-- transaction stops after 10 seconds instead of holding up the till.

SET SESSION lock_wait_timeout = 10;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_refunds' AND COLUMN_NAME = 'cash_amount'
    ),
    'SELECT 1',
    'ALTER TABLE pos_refunds ADD COLUMN cash_amount DECIMAL(18,2) DEFAULT NULL AFTER amount'
);
PREPARE refund_cash_step FROM @sql;
EXECUTE refund_cash_step;
DEALLOCATE PREPARE refund_cash_step;
