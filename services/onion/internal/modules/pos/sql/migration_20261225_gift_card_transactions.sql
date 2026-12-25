-- Create the gift card ledger where it is missing. It was added to pos/schema.sql after databases
-- had already recorded that file as applied, so those never got the table.
--
-- Safe to re-run: the table is created only when absent.

CREATE TABLE IF NOT EXISTS `pos_gift_card_transactions` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `gift_card_id` bigint NOT NULL,
  `owner_id` bigint NOT NULL,
  `business_id` bigint NOT NULL DEFAULT '0',
  `type` enum('issue','redeem','top_up','refund','adjustment') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `order_ref` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `amount` decimal(10,2) NOT NULL,
  `balance_after` decimal(10,2) NOT NULL,
  `created_by` bigint NOT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_gift_card_transaction_ref` (`gift_card_id`,`type`,`order_ref`),
  KEY `idx_pos_gift_card_transactions_business` (`business_id`,`created_at`),
  KEY `idx_pos_gift_card_transactions_card` (`gift_card_id`,`created_at`),
  KEY `idx_pos_gift_card_transactions_order_ref` (`business_id`,`order_ref`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
