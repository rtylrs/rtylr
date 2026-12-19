-- The cash currencies a business accepts besides its base currency. The base
-- stays in businesses.currency, its one source, and is always accepted, so it
-- has no row here.
--
-- minor_units is how many decimals the currency's amounts carry (2 for USD, 3
-- for KWD, 0 for JPY), copied from the ISO 4217 table when the currency is
-- added. Removing a currency keeps its row with removed_at set, so the
-- business's past entries in that currency still find their decimals, and
-- adding it again brings the same row back. Rows are only ever read and
-- written for one business_id.
CREATE TABLE IF NOT EXISTS `business_currencies` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `code` char(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `minor_units` tinyint unsigned NOT NULL,
  `position` int NOT NULL DEFAULT 0,
  `created_by` bigint DEFAULT NULL,
  `removed_at` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_business_currencies_code` (`business_id`, `code`),
  KEY `idx_business_currencies_listed` (`business_id`, `removed_at`, `position`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
