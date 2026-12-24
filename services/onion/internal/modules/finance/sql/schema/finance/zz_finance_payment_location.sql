-- The till location whose drawer took a customer's tab payment. Only the till
-- writes it, and only while the business posts its Register to Finance; the
-- journal then books a cash payment to that drawer instead of Cash (1000).
-- Rows from before keep NULL and are never posted again. Nullable and last,
-- so MySQL adds it in place. Guarded so running it again changes nothing.

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_payments' AND COLUMN_NAME = 'location_id'
    ),
    'ALTER TABLE finance_payments ADD COLUMN `location_id` bigint DEFAULT NULL',
    'SELECT 1'
);
PREPARE finance_payment_location_step FROM @sql;
EXECUTE finance_payment_location_step;
DEALLOCATE PREPARE finance_payment_location_step;
