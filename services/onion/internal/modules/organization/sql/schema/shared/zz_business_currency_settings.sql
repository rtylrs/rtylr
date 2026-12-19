-- Per-business settings for the currencies a business takes at the till.
--
-- register_rate_gap_percent: a Register entry recorded with the till's own
-- exchange rate (an entry made offline keeps the rate the till had) is marked
-- for a manager's review when that rate differs from the business's rate in
-- use by more than this percentage. It is never refused. A business with no
-- row uses the default in internal/platform/currency (5 percent).
CREATE TABLE IF NOT EXISTS `business_currency_settings` (
  `business_id` bigint NOT NULL,
  `register_rate_gap_percent` decimal(5,2) NOT NULL,
  `updated_by` bigint DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
