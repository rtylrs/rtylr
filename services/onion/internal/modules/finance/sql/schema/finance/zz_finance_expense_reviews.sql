-- One row per review of an expense paid at the till: what the manager decided
-- (confirm, correct, reject, settle or write_off), who decided it and what had
-- been paid. A review that moves money in the journal is posted under this
-- row's id, so it can only post once. account_id is where the money of a
-- settled expense came back to; empty means Cash.
--
-- The new review states (rejected, settled, written_off) fit the varchar(16)
-- review_status of finance_expenses and pos_cash_movements, so neither table
-- changes. Fresh databases get the table from finance/schema.sql, so this is a
-- no-op there and can be run again.
CREATE TABLE IF NOT EXISTS `finance_expense_review_events` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `expense_id` bigint NOT NULL,
  `review_version` int NOT NULL,
  `action` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `amount` decimal(19,3) NOT NULL,
  `currency` varchar(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `account_id` bigint DEFAULT NULL,
  `actor_id` bigint NOT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_finance_expense_review_events_version` (`business_id`,`expense_id`,`review_version`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
