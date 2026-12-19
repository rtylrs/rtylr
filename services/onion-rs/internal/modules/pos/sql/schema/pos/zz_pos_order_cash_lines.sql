-- Sales and change in any currency (see the CREATE in v2_schema.sql).
-- Creating the table is idempotent, so running this again changes nothing.
--
-- A sale paid in more than one currency, or with change in another, keeps one
-- row per currency each way: 'tendered' is cash the customer handed over and
-- 'change' is cash handed back. Each row keeps the rate it was taken at (the
-- till's rate, even offline), the server's rate when they differed, a flag
-- for a manager when the gap is above the business's threshold, and its value
-- in the base currency. A sale paid in its own currency alone has no rows and
-- counts through pos_orders.cash_amount as before.
--
-- Every row also keeps the order's own currency and the rate it was valued at
-- (the till's order rate, a line's rate in that currency, or the server's),
-- with the server's rate and a flag when they differ, so the rate that
-- decided whether the cash covered the sale is never lost.
--
-- One row per order, direction and currency: the payment that writes them is
-- one transaction, and a retried payment is refused as already paid.

CREATE TABLE IF NOT EXISTS `pos_order_cash_lines` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `order_id` bigint NOT NULL,
  `session_id` bigint DEFAULT NULL,
  `direction` enum('tendered','change') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `amount` decimal(19,3) NOT NULL,
  `exchange_rate` decimal(24,10) NOT NULL,
  `server_exchange_rate` decimal(24,10) DEFAULT NULL,
  `rate_flag` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `base_amount` decimal(19,3) NOT NULL,
  `order_currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `order_exchange_rate` decimal(24,10) NOT NULL,
  `order_server_exchange_rate` decimal(24,10) DEFAULT NULL,
  `order_rate_flag` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_order_cash_lines_currency` (`business_id`,`order_id`,`direction`,`currency`),
  KEY `idx_pos_order_cash_lines_session` (`business_id`,`session_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
