-- Store credit carries deposits a customer leaves with the business and spends
-- later. A balance is per customer and currency, amounts are exact to three
-- decimals like Register entries, and every change is a transaction row: the
-- amount is the signed change to the balance, a client_ref makes a till's
-- write idempotent, and a mistake is undone by a reversal row pointing at the
-- row it reverses, never by an edit or a delete. Nothing read or wrote these
-- tables before, so the reshaping changes no data. Guarded so running it again
-- changes nothing.

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit' AND COLUMN_NAME = 'currency'
    ),
    'ALTER TABLE pos_store_credit ADD COLUMN `currency` varchar(3) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT ''USD'' AFTER `customer_id`',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit' AND COLUMN_NAME = 'balance'
          AND COLUMN_TYPE NOT LIKE 'decimal(19,3)'
    ),
    'ALTER TABLE pos_store_credit MODIFY COLUMN `balance` decimal(19,3) NOT NULL DEFAULT ''0.000''',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit' AND INDEX_NAME = 'uq_pos_store_credit_customer_currency'
    ),
    'ALTER TABLE pos_store_credit ADD UNIQUE KEY `uq_pos_store_credit_customer_currency` (`business_id`,`customer_id`,`currency`)',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit' AND INDEX_NAME = 'unique_customer_credit'
    ),
    'ALTER TABLE pos_store_credit DROP INDEX `unique_customer_credit`',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND COLUMN_NAME = 'type'
          AND COLUMN_TYPE NOT LIKE '%''reversal''%'
    ),
    'ALTER TABLE pos_store_credit_transactions MODIFY COLUMN `type` enum(''issue'',''redeem'',''refund_credit'',''adjust'',''deposit'',''reversal'') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND COLUMN_NAME = 'currency'
    ),
    'ALTER TABLE pos_store_credit_transactions ADD COLUMN `currency` varchar(3) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT ''USD'' AFTER `type`',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND COLUMN_NAME = 'amount'
          AND COLUMN_TYPE NOT LIKE 'decimal(19,3)'
    ),
    'ALTER TABLE pos_store_credit_transactions MODIFY COLUMN `amount` decimal(19,3) NOT NULL',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND COLUMN_NAME = 'balance_after'
          AND COLUMN_TYPE NOT LIKE 'decimal(19,3)'
    ),
    'ALTER TABLE pos_store_credit_transactions MODIFY COLUMN `balance_after` decimal(19,3) NOT NULL',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND COLUMN_NAME = 'client_ref'
    ),
    'ALTER TABLE pos_store_credit_transactions ADD COLUMN `client_ref` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `balance_after`, ADD COLUMN `register_entry_id` bigint DEFAULT NULL AFTER `client_ref`, ADD COLUMN `location_id` bigint DEFAULT NULL AFTER `register_entry_id`, ADD COLUMN `reverses_id` bigint DEFAULT NULL AFTER `location_id`, ADD COLUMN `created_by` bigint DEFAULT NULL AFTER `reverses_id`',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND INDEX_NAME = 'uq_pos_credit_tx_client_ref'
    ),
    'ALTER TABLE pos_store_credit_transactions ADD UNIQUE KEY `uq_pos_credit_tx_client_ref` (`business_id`,`client_ref`)',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_store_credit_transactions' AND INDEX_NAME = 'uq_pos_credit_tx_reverses'
    ),
    'ALTER TABLE pos_store_credit_transactions ADD UNIQUE KEY `uq_pos_credit_tx_reverses` (`business_id`,`reverses_id`)',
    'SELECT 1'
);
PREPARE pos_store_credit_step FROM @sql;
EXECUTE pos_store_credit_step;
DEALLOCATE PREPARE pos_store_credit_step;
