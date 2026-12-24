-- The till's Idempotency-Key for a refund. A retried refund with the same key
-- returns the refund already recorded instead of paying the customer twice.
--
-- Safe to re-run: the column and the unique key are added only when missing.
-- Refunds recorded before this column existed keep NULL, which the unique key
-- allows any number of times.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_refunds' AND COLUMN_NAME = 'idempotency_key'
    ),
    'SELECT 1',
    'ALTER TABLE pos_refunds ADD COLUMN idempotency_key VARCHAR(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER refunded_by'
);
PREPARE refund_idempotency_step FROM @sql;
EXECUTE refund_idempotency_step;
DEALLOCATE PREPARE refund_idempotency_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_refunds' AND INDEX_NAME = 'uk_pos_refunds_business_idempotency'
    ),
    'SELECT 1',
    'ALTER TABLE pos_refunds ADD UNIQUE KEY uk_pos_refunds_business_idempotency (business_id, idempotency_key)'
);
PREPARE refund_idempotency_step FROM @sql;
EXECUTE refund_idempotency_step;
DEALLOCATE PREPARE refund_idempotency_step;
