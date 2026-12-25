-- Who takes a delivery order to the customer: one row per order that has a
-- driver, none when it has not (see the CREATE in v2_schema.sql).
--
-- A table of its own rather than a column on pos_orders: that table has a
-- FULLTEXT index, so MySQL can only add a column to it by copying it, which
-- would stop every sale while it runs.
--
-- Creating the table is idempotent, so running this again changes nothing.

SET SESSION lock_wait_timeout = 10;

CREATE TABLE IF NOT EXISTS `pos_order_drivers` (
  `business_id` bigint NOT NULL,
  `order_id` bigint NOT NULL,
  `driver_user_id` bigint NOT NULL,
  `assigned_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`order_id`),
  KEY `idx_pos_order_drivers_driver` (`business_id`,`driver_user_id`,`order_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
