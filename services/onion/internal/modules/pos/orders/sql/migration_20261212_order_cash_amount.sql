-- The cash part of an order's payment: the money that stays in the drawer.
-- A split tender records one payment_method, the method that covered the
-- largest share, so the drawer counted a $60 card and $40 cash sale as $100 of
-- card and none of cash. Drawer totals now add up this column instead.
--
-- Safe to re-run: the column is added only when missing, and only rows still
-- without a value are filled in. NULL means "not known", and the drawer
-- queries then fall back to the order's payment_method, as they did before.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_orders' AND COLUMN_NAME = 'cash_amount'
    ),
    'SELECT 1',
    'ALTER TABLE pos_orders ADD COLUMN cash_amount DECIMAL(10,2) DEFAULT NULL AFTER change_due'
);
PREPARE order_cash_amount_step FROM @sql;
EXECUTE order_cash_amount_step;
DEALLOCATE PREPARE order_cash_amount_step;

-- Every order paid before this column existed was paid by one method, so its
-- cash part is its whole total when that method was cash and nothing otherwise.
UPDATE pos_orders
SET cash_amount = CASE WHEN payment_method = 'cash' THEN total ELSE 0 END
WHERE cash_amount IS NULL
  AND payment_status IN ('paid', 'refunded');
