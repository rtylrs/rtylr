-- One use of stock recorded at the till: waste now, and later staff meals,
-- used in service and supplier returns. The till generates client_key once per
-- entry, so a retried or replayed entry is recorded once. The entry's
-- stock_ledger rows have reference_type 'pos_stock_use' and reference_id set
-- to this id, which uq_ledger_reference keeps unique per product and location.
-- actor_verified is 0 when the PIN employee was no longer active staff of the
-- location when the entry arrived: it is kept for review, never refused.
-- occurred_at (UTC) and the cost columns are explained in
-- zz_pos_stock_uses_cost.sql, which adds them where this table already exists.
CREATE TABLE IF NOT EXISTS `pos_stock_uses` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `client_key` varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `use_kind` varchar(20) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `location_id` bigint NOT NULL,
  `product_id` bigint NOT NULL,
  `quantity` decimal(14,3) NOT NULL,
  `reason` varchar(255) DEFAULT NULL,
  `actor_id` bigint NOT NULL,
  `actor_verified` tinyint(1) NOT NULL DEFAULT '0',
  `recorded_by` bigint NOT NULL,
  `order_id` bigint DEFAULT NULL,
  `related_user_id` bigint DEFAULT NULL,
  `movement_id` bigint DEFAULT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `occurred_at` datetime DEFAULT NULL,
  `cost` decimal(18,3) DEFAULT NULL,
  `cost_currency` char(3) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL,
  `cost_state` varchar(20) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_stock_uses_client_key` (`business_id`,`client_key`),
  KEY `idx_pos_stock_uses_location` (`business_id`,`location_id`,`created_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
