-- How far the flag check has read pos_audit_log, which is append only and so
-- cannot mark its own lines. Business 0 is everyone's position; a business has
-- its own row only while one of its lines waits to be tried again.
CREATE TABLE IF NOT EXISTS `pos_history_flag_cursors` (
  `business_id` bigint NOT NULL,
  `last_id` bigint NOT NULL,
  `seen_id` bigint NOT NULL,
  PRIMARY KEY (`business_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
