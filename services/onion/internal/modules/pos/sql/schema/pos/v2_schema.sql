CREATE TABLE IF NOT EXISTS `pos_floors` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `branch_id` bigint NOT NULL,
  `name` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `sort_order` int DEFAULT '0',
  `is_active` tinyint(1) DEFAULT '1',
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_floors_branch` (`branch_id`),
  KEY `idx_pos_floors_business_branch` (`business_id`,`branch_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;



CREATE TABLE IF NOT EXISTS `pos_terminals` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `branch_id` bigint NOT NULL,
  `name` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `device_id` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `is_active` tinyint(1) DEFAULT '1',
  `last_seen_at` timestamp NULL DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  `type` enum('pos','kds','self_service','other') CHARACTER SET utf8mb3 COLLATE utf8mb3_unicode_ci DEFAULT 'pos',
  PRIMARY KEY (`id`),
  KEY `idx_terminals_branch` (`branch_id`),
  KEY `idx_pos_terminals_business_branch` (`business_id`,`branch_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;



CREATE TABLE IF NOT EXISTS `pos_order_payments` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `order_id` bigint NOT NULL,
  `method` enum('cash','card','online','gift_card','store_credit','other') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `amount` decimal(18,2) NOT NULL,
  `reference` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `card_last4` varchar(4) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `gift_card_code` varchar(50) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_payments_order` (`order_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- The cash of a sale paid in more than one currency, or with change in
-- another: one row per currency each way, at the rate it was taken at.
-- Brought to existing databases by zz_pos_order_cash_lines.sql.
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

-- The driver of a delivery order, when it has one.
-- Brought to existing databases by zz_pos_order_drivers.sql.
CREATE TABLE IF NOT EXISTS `pos_order_drivers` (
  `business_id` bigint NOT NULL,
  `order_id` bigint NOT NULL,
  `driver_user_id` bigint NOT NULL,
  `assigned_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`order_id`),
  KEY `idx_pos_order_drivers_driver` (`business_id`,`driver_user_id`,`order_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;



-- The POS History: append-only, written only by the server. Columns added
-- after the table first shipped are brought to existing databases by
-- zz_pos_history.sql.
CREATE TABLE IF NOT EXISTS `pos_audit_log` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `branch_id` bigint NOT NULL,
  `terminal_id` bigint DEFAULT NULL,
  `session_id` bigint DEFAULT NULL,
  `employee_id` bigint NOT NULL,
  `pos_user_id` bigint DEFAULT NULL,
  `recorded_by_user_id` bigint DEFAULT NULL,
  `action` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `entity_type` varchar(50) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `entity_id` bigint DEFAULT NULL,
  `details` json DEFAULT (json_object()),
  `reason` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `note` varchar(1000) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `before_state` json DEFAULT NULL,
  `after_state` json DEFAULT NULL,
  `corrects_id` bigint DEFAULT NULL,
  `history_key` varchar(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `ip_address` varchar(45) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_audit_log_history_key` (`business_id`,`history_key`),
  KEY `idx_audit_business` (`business_id`,`created_at`),
  KEY `idx_pos_audit_log_register` (`business_id`,`branch_id`,`created_at`),
  KEY `idx_audit_action` (`action`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Each row is one Register entry: any money or goods event at the till. Columns
-- added after the table first shipped are brought to existing databases by
-- zz_pos_register_entries.sql and zz_pos_register_places.sql.
CREATE TABLE IF NOT EXISTS `pos_cash_movements` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `branch_id` bigint NOT NULL,
  `terminal_id` bigint DEFAULT NULL,
  `session_id` bigint NOT NULL,
  `employee_id` bigint NOT NULL,
  `recorded_by_user_id` bigint DEFAULT NULL,
  `pos_user_id` bigint DEFAULT NULL,
  `client_entry_id` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `swap_key` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `type` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `amount` decimal(19,3) NOT NULL,
  `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `exchange_rate` decimal(24,10) DEFAULT NULL,
  `server_exchange_rate` decimal(24,10) DEFAULT NULL,
  `rate_flag` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `base_amount` decimal(19,3) DEFAULT NULL,
  `base_currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `payment_method` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'cash',
  `from_place` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `from_place_id` bigint DEFAULT NULL,
  `to_place` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `to_place_id` bigint DEFAULT NULL,
  `category_id` bigint DEFAULT NULL,
  `supplier_id` bigint DEFAULT NULL,
  `customer_id` bigint DEFAULT NULL,
  `related_user_id` bigint DEFAULT NULL,
  `reference_number` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `receipt_name` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `description` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci,
  `reason` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci,
  `note` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci,
  `attachment_url` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `review_status` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'none',
  `reviewed_by` bigint DEFAULT NULL,
  `reviewed_at` timestamp NULL DEFAULT NULL,
  `approved_by` bigint DEFAULT NULL,
  `occurred_at` timestamp NULL DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  `review_version` int NOT NULL DEFAULT '0',
  `void_of_id` bigint DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_cash_movements_client_entry` (`business_id`,`client_entry_id`),
  UNIQUE KEY `uq_pos_cash_movements_swap_leg` (`business_id`,`swap_key`,`type`),
  UNIQUE KEY `uq_pos_cash_movements_void_of` (`business_id`,`void_of_id`),
  KEY `idx_cash_session` (`session_id`),
  KEY `idx_pos_cash_movements_business_session` (`business_id`,`session_id`),
  KEY `idx_pos_cash_movements_business_review` (`business_id`,`review_status`),
  KEY `idx_pos_cash_movements_business_from_place` (`business_id`,`from_place`,`from_place_id`),
  KEY `idx_pos_cash_movements_business_to_place` (`business_id`,`to_place`,`to_place_id`),
  KEY `idx_pos_cash_movements_business_supplier` (`business_id`,`supplier_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS `pos_session_close_counts` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `session_id` bigint NOT NULL,
  `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `expected` decimal(19,3) NOT NULL,
  `counted` decimal(19,3) DEFAULT NULL,
  `difference` decimal(19,3) DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  `history_actor_id` bigint NULL DEFAULT NULL,
  `history_branch_id` bigint NULL DEFAULT NULL,
  `history_due_at` timestamp NULL DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `idx_pos_session_history_due` (`history_due_at`,`id`),
  UNIQUE KEY `uq_pos_session_close_counts_currency` (`business_id`,`session_id`,`currency`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Records a Register entry created elsewhere (a Finance expense, a journal entry,
-- a stock movement), so the entry and everything it caused can be found from
-- either side.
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

CREATE TABLE IF NOT EXISTS `pos_loyalty_config` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `is_enabled` tinyint(1) DEFAULT '0',
  `points_per_dollar` decimal(5,2) DEFAULT '1.00',
  `redemption_rate` decimal(5,2) DEFAULT '0.01',
  `min_redeem_points` int DEFAULT '100',
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `business_id` (`business_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS `pos_loyalty_transactions` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `customer_id` bigint NOT NULL,
  `order_id` bigint DEFAULT NULL,
  `type` enum('earn','redeem','adjust','expire') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `points` int NOT NULL,
  `balance_after` int NOT NULL,
  `note` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_loyalty_customer` (`customer_id`),
  KEY `idx_pos_loyalty_tx_business_customer` (`business_id`,`customer_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS `pos_store_credit` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `customer_id` bigint NOT NULL,
  `currency` varchar(3) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'USD',
  `balance` decimal(19,3) NOT NULL DEFAULT '0.000',
  `updated_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_store_credit_customer_currency` (`business_id`,`customer_id`,`currency`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS `pos_store_credit_transactions` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `customer_id` bigint NOT NULL,
  `order_id` bigint DEFAULT NULL,
  `type` enum('issue','redeem','refund_credit','adjust','deposit','reversal') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `currency` varchar(3) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'USD',
  `amount` decimal(19,3) NOT NULL,
  `balance_after` decimal(19,3) NOT NULL,
  `client_ref` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `register_entry_id` bigint DEFAULT NULL,
  `location_id` bigint DEFAULT NULL,
  `reverses_id` bigint DEFAULT NULL,
  `created_by` bigint DEFAULT NULL,
  `note` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_credit_customer` (`customer_id`),
  KEY `idx_pos_credit_tx_business_customer` (`business_id`,`customer_id`),
  UNIQUE KEY `uq_pos_credit_tx_client_ref` (`business_id`,`client_ref`),
  UNIQUE KEY `uq_pos_credit_tx_reverses` (`business_id`,`reverses_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS `pos_scheduled_prices` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `product_id` bigint NOT NULL,
  `branch_id` bigint DEFAULT NULL,
  `price` decimal(10,2) NOT NULL,
  `start_time` time NOT NULL,
  `end_time` time NOT NULL,
  `days_of_week` varchar(20) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT '0123456',
  `name` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `is_active` tinyint(1) DEFAULT '1',
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_scheduled_product` (`product_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- ── ERP product fields used by POS ───────────────────────────────
-- (Run these against erp_products when bootstrapping an older database)
-- ALTER TABLE erp_products
--   ADD COLUMN IF NOT EXISTS barcode VARCHAR(100) DEFAULT NULL,
--   ADD COLUMN IF NOT EXISTS tax_class VARCHAR(50) DEFAULT 'standard',
--   ADD COLUMN IF NOT EXISTS variant_of BIGINT DEFAULT NULL,
--   ADD COLUMN IF NOT EXISTS variant_name VARCHAR(100) DEFAULT NULL;

-- ── Add loyalty_points and store_credit to customers ─────────────
-- ALTER TABLE pos_customers
--   ADD COLUMN IF NOT EXISTS loyalty_points INT DEFAULT 0,
--   ADD COLUMN IF NOT EXISTS store_credit DECIMAL(10,2) DEFAULT 0;
