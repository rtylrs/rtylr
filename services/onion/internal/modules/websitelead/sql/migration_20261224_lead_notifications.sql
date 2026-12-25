-- Internal alerts for website leads. notify_requested_at is written with the
-- lead itself, so a saved lead always carries its alert request. Leads saved
-- before this migration keep NULL and are never alerted automatically.
-- Every step is a no-op when already applied, so a stopped run can be retried.

SET @lead_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'voxire_website_leads' AND column_name = 'submission_key') = 0,
    'ALTER TABLE voxire_website_leads ADD COLUMN submission_key varchar(36) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL', 'SELECT 1');
PREPARE lead_stmt FROM @lead_sql;
EXECUTE lead_stmt;
DEALLOCATE PREPARE lead_stmt;

SET @lead_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'voxire_website_leads' AND column_name = 'notify_requested_at') = 0,
    'ALTER TABLE voxire_website_leads ADD COLUMN notify_requested_at timestamp NULL DEFAULT NULL', 'SELECT 1');
PREPARE lead_stmt FROM @lead_sql;
EXECUTE lead_stmt;
DEALLOCATE PREPARE lead_stmt;

SET @lead_sql := IF((SELECT COUNT(*) FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'voxire_website_leads' AND index_name = 'uk_website_leads_submission') = 0,
    'ALTER TABLE voxire_website_leads ADD UNIQUE KEY uk_website_leads_submission (submission_key)', 'SELECT 1');
PREPARE lead_stmt FROM @lead_sql;
EXECUTE lead_stmt;
DEALLOCATE PREPARE lead_stmt;

SET @lead_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'email_jobs' AND column_name = 'provider_message_id') = 0,
    'ALTER TABLE email_jobs ADD COLUMN provider_message_id varchar(100) DEFAULT NULL', 'SELECT 1');
PREPARE lead_stmt FROM @lead_sql;
EXECUTE lead_stmt;
DEALLOCATE PREPARE lead_stmt;

-- One row per lead and team address. It outlives the email job, which is
-- deleted after seven days, and holds no visitor data.
CREATE TABLE IF NOT EXISTS `voxire_lead_notifications` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `lead_id` bigint NOT NULL,
  `recipient` varchar(320) NOT NULL,
  `dedupe_key` varchar(191) NOT NULL,
  `status` enum('queued','accepted','failed') NOT NULL DEFAULT 'queued',
  `provider_message_id` varchar(100) DEFAULT NULL,
  `last_error` varchar(255) DEFAULT NULL,
  `accepted_at` timestamp NULL DEFAULT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_lead_notifications_dedupe` (`dedupe_key`),
  KEY `idx_lead_notifications_lead` (`lead_id`),
  KEY `idx_lead_notifications_status` (`status`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;
