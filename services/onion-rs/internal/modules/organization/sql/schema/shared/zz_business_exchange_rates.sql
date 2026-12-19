-- Exchange rates for each currency a business accepts besides its base.
--
-- A rate says how much of the currency one unit of the base currency buys:
-- with a USD base, LBP is 89500 and EUR about 0.92. That is how tills quote it,
-- and it stays exact for weak currencies, where the inverse would need more
-- decimals than any column keeps.
--
-- auto_rate is the latest rate from the daily refresh. manual_rate is a
-- manager's override; while it is set it is the rate in use. The base currency
-- has no row: its rate is always 1.
CREATE TABLE IF NOT EXISTS `business_exchange_rates` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `code` char(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `auto_rate` decimal(24,10) DEFAULT NULL,
  `auto_rate_at` datetime DEFAULT NULL,
  `manual_rate` decimal(24,10) DEFAULT NULL,
  `manual_rate_by` bigint DEFAULT NULL,
  `manual_rate_at` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_business_exchange_rates_code` (`business_id`, `code`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Every change to a business's rate in use, newest last. Rows are only ever
-- added: a rate change never edits or removes an earlier one.
CREATE TABLE IF NOT EXISTS `business_exchange_rate_changes` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `code` char(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `previous_rate` decimal(24,10) DEFAULT NULL,
  `rate` decimal(24,10) DEFAULT NULL,
  `source` enum('auto','manual','manual_cleared') CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `changed_by` bigint DEFAULT NULL,
  `changed_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_business_exchange_rate_changes_code` (`business_id`, `code`, `id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
