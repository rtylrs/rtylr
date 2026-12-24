-- Currency swaps and per-currency close counts (see the CREATEs in
-- v2_schema.sql). Every step is guarded so a stopped run can be retried, and
-- running it again changes nothing.
--
-- A currency swap is two Register entries: a swap_out leg taking one currency
-- out of the drawer and a swap_in leg bringing another in. Both carry the
-- swap_key the till generated once per swap; a leg type appears once per key,
-- so a retried swap never records a leg twice.
--
-- pos_session_close_counts keeps one row per currency of a closed session:
-- what the drawer should have held, what was counted and the difference.
-- counted and difference are NULL for a currency that was not counted.

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements' AND COLUMN_NAME = 'swap_key'
    ),
    'ALTER TABLE pos_cash_movements ADD COLUMN `swap_key` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `client_entry_id`',
    'SELECT 1'
);
PREPARE register_swap_step FROM @sql;
EXECUTE register_swap_step;
DEALLOCATE PREPARE register_swap_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements' AND INDEX_NAME = 'uq_pos_cash_movements_swap_leg'
    ),
    'ALTER TABLE pos_cash_movements ADD UNIQUE KEY `uq_pos_cash_movements_swap_leg` (`business_id`,`swap_key`,`type`)',
    'SELECT 1'
);
PREPARE register_swap_step FROM @sql;
EXECUTE register_swap_step;
DEALLOCATE PREPARE register_swap_step;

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
