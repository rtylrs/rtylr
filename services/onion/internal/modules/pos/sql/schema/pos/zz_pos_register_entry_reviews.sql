-- One row per decision a manager took at the till on a Register entry that is
-- not an expense. Finance keeps the decisions on expenses in
-- finance_expense_review_events. entry_id is the money that went out for a
-- currency swap, whose two legs are decided on together.
--
-- amount, currency and account_id are for decisions that move money in the
-- journal. No decision does yet, so they are empty.
CREATE TABLE IF NOT EXISTS `pos_register_entry_reviews` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `entry_id` bigint NOT NULL,
  `review_version` int NOT NULL,
  `action` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `reason` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `amount` decimal(19,3) DEFAULT NULL,
  `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `account_id` bigint DEFAULT NULL,
  `actor_id` bigint NOT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_register_entry_reviews_version` (`business_id`,`entry_id`,`review_version`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
