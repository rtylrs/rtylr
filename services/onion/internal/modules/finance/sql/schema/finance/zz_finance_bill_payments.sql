-- A bill can be paid in parts, from the till or elsewhere, and a delivery on
-- account at the till opens a bill of its own. Bills therefore keep what has
-- been paid, the record they came from (once per business), the supplier's
-- invoice reference and its photo. Each payment is kept with the amount that
-- was paid and the part applied to the bill: an offline payment above the
-- balance is recorded, never refused, so the two can differ.
--
-- The amount widens to hold lira bills, which overflowed decimal(10,2). That
-- copies the table, so it runs only while the column is still narrower.
-- Fresh databases get all of it from finance/schema.sql, so every step here
-- is a no-op there, and running the file again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_bills' AND COLUMN_NAME = 'amount_paid'
    ),
    'SELECT 1',
    'ALTER TABLE finance_bills
        ADD COLUMN `amount_paid` decimal(18,2) NOT NULL DEFAULT ''0.00'',
        ADD COLUMN `source_type` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
        ADD COLUMN `source_id` bigint DEFAULT NULL,
        ADD COLUMN `reference` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
        ADD COLUMN `attachment_url` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL'
);
PREPARE finance_bill_payments_step FROM @sql;
EXECUTE finance_bill_payments_step;
DEALLOCATE PREPARE finance_bill_payments_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_bills'
          AND INDEX_NAME = 'uq_finance_bills_business_source'
    ),
    'SELECT 1',
    'ALTER TABLE finance_bills ADD UNIQUE KEY `uq_finance_bills_business_source` (`business_id`,`source_type`,`source_id`)'
);
PREPARE finance_bill_payments_step FROM @sql;
EXECUTE finance_bill_payments_step;
DEALLOCATE PREPARE finance_bill_payments_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_bills'
          AND COLUMN_NAME = 'amount' AND NUMERIC_PRECISION < 18
    ),
    'ALTER TABLE finance_bills MODIFY COLUMN `amount` decimal(18,2) NOT NULL',
    'SELECT 1'
);
PREPARE finance_bill_payments_step FROM @sql;
EXECUTE finance_bill_payments_step;
DEALLOCATE PREPARE finance_bill_payments_step;

CREATE TABLE IF NOT EXISTS `finance_bill_payments` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `owner_id` bigint NOT NULL,
  `business_id` bigint NOT NULL,
  `bill_id` bigint NOT NULL,
  `amount` decimal(18,2) NOT NULL,
  `applied_amount` decimal(18,2) NOT NULL,
  `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `method` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `paid_on` date NOT NULL,
  `source_type` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `source_id` bigint DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_finance_bill_payments_business_source` (`business_id`,`source_type`,`source_id`),
  KEY `idx_finance_bill_payments_business_bill` (`business_id`,`bill_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
