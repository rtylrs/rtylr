-- The reasons a cashier picks from when voiding, refunding or discounting an
-- order, one list per kind of action, edited by the owner in Dash. Saving a
-- list adds a version and never changes an earlier one; the highest version
-- is the current list. A business with no version for a kind is offered the
-- built-in reasons, which live in code, not here.
CREATE TABLE IF NOT EXISTS `pos_reason_lists` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `kind` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `version` int NOT NULL,
  `created_by` bigint NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_reason_lists_version` (`business_id`, `kind`, `version`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- One reason of a saved list: a built-in code, or the owner's own label.
CREATE TABLE IF NOT EXISTS `pos_reason_list_items` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `list_id` bigint NOT NULL,
  `position` int NOT NULL,
  `code` varchar(64) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL,
  `label` varchar(120) DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `idx_pos_reason_list_items_list` (`business_id`, `list_id`, `position`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
