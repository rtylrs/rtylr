-- Turns pos_cash_movements into the Register entry table (see the CREATE in
-- v2_schema.sql). Every step is guarded so a stopped run can be retried.
--
-- Type fix: the POS sent "paid out" as a pickup and "paid in" as an adjustment.
-- Since the table was created (11 Apr 2026) the only callers of those two
-- endpoints were the web and desktop POS paid-out and paid-in buttons, so every
-- such row is rewritten to cash_out and cash_in. A row written by a direct API
-- call with a user token cannot be told apart and is rewritten the same way.

-- Widen the type from a fixed enum to text checked by the application, and
-- the amount so a large lira payout fits.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'type' AND DATA_TYPE = 'enum'
    ),
    'ALTER TABLE pos_cash_movements MODIFY COLUMN `type` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL',
    'SELECT 1'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'amount' AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE pos_cash_movements MODIFY COLUMN `amount` decimal(18,2) NOT NULL',
    'SELECT 1'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'recorded_by_user_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `recorded_by_user_id` bigint DEFAULT NULL AFTER `employee_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'pos_user_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `pos_user_id` bigint DEFAULT NULL AFTER `recorded_by_user_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'client_entry_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `client_entry_id` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `pos_user_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'currency'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `amount`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'exchange_rate'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `exchange_rate` decimal(24,10) DEFAULT NULL AFTER `currency`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'base_amount'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `base_amount` decimal(18,2) DEFAULT NULL AFTER `exchange_rate`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'base_currency'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `base_currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `base_amount`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'payment_method'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `payment_method` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT ''cash'' AFTER `base_currency`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'category_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `category_id` bigint DEFAULT NULL AFTER `payment_method`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'supplier_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `supplier_id` bigint DEFAULT NULL AFTER `category_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'customer_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `customer_id` bigint DEFAULT NULL AFTER `supplier_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'related_user_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `related_user_id` bigint DEFAULT NULL AFTER `customer_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'reference_number'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `reference_number` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `related_user_id`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'receipt_name'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `receipt_name` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `reference_number`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'description'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `description` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci AFTER `receipt_name`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'attachment_url'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `attachment_url` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `reason`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'review_status'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `review_status` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT ''none'' AFTER `attachment_url`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'reviewed_by'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `reviewed_by` bigint DEFAULT NULL AFTER `review_status`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'reviewed_at'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `reviewed_at` timestamp NULL DEFAULT NULL AFTER `reviewed_by`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'occurred_at'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `occurred_at` timestamp NULL DEFAULT NULL AFTER `approved_by`'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND INDEX_NAME = 'uq_pos_cash_movements_client_entry'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD UNIQUE KEY `uq_pos_cash_movements_client_entry` (`business_id`,`client_entry_id`)'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND INDEX_NAME = 'idx_pos_cash_movements_business_review'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD KEY `idx_pos_cash_movements_business_review` (`business_id`,`review_status`)'
);
PREPARE register_entry_step FROM @sql;
EXECUTE register_entry_step;
DEALLOCATE PREPARE register_entry_step;

CREATE TABLE IF NOT EXISTS `pos_register_entry_links` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `entry_id` bigint NOT NULL,
  `kind` varchar(40) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `record_id` bigint NOT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_register_entry_links` (`business_id`,`entry_id`,`kind`,`record_id`),
  KEY `idx_pos_register_entry_links_record` (`business_id`,`kind`,`record_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

UPDATE pos_cash_movements SET `type` = 'cash_out' WHERE `type` = 'pickup';
UPDATE pos_cash_movements SET `type` = 'cash_in' WHERE `type` = 'adjustment';

-- Rows written before this change were recorded under the device's account.
UPDATE pos_cash_movements SET recorded_by_user_id = employee_id WHERE recorded_by_user_id IS NULL;
UPDATE pos_cash_movements SET occurred_at = created_at WHERE occurred_at IS NULL;

-- Existing rows were all cash in the location's currency. The base currency is
-- the business's. Where the two differ the rate used was never stored, so the
-- rate and base amount stay NULL (unknown) rather than being guessed.
UPDATE pos_cash_movements m
JOIN businesses b ON b.id = m.business_id
SET m.base_currency = UPPER(COALESCE(NULLIF(TRIM(b.currency), ''), 'USD'))
WHERE m.base_currency = '';

UPDATE pos_cash_movements m
LEFT JOIN pos_locations l ON l.id = m.branch_id AND l.business_id = m.business_id
SET m.currency = UPPER(COALESCE(NULLIF(TRIM(l.currency), ''), m.base_currency))
WHERE m.currency = '';

UPDATE pos_cash_movements
SET exchange_rate = 1, base_amount = amount
WHERE base_amount IS NULL AND exchange_rate IS NULL AND currency <> '' AND currency = base_currency;
