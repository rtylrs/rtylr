-- Channels are in_app, email or push, checked by the backend. Rows that belong to a
-- person go with their account: the user foreign keys cascade, so deleting a
-- user needs no write into these tables from the organization module.
-- One person's choice for one event on one channel, in one business. A
-- missing row means the workspace default, then the built-in default.
CREATE TABLE IF NOT EXISTS `hub_notification_preferences` (
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `event_type` varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `channel` varchar(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `enabled` tinyint(1) NOT NULL,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`user_id`,`event_type`,`channel`),
  KEY `idx_hub_notification_preferences_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_preferences_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- A business's starting choice for an event on a channel, set by an admin.
CREATE TABLE IF NOT EXISTS `hub_notification_defaults` (
  `business_id` bigint NOT NULL,
  `event_type` varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `channel` varchar(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `enabled` tinyint(1) NOT NULL,
  `updated_by` bigint DEFAULT NULL,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`event_type`,`channel`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- How and when one person wants email and push in one business: right away
-- or a daily summary, and quiet hours in their own time zone.
CREATE TABLE IF NOT EXISTS `hub_notification_settings` (
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `email_mode` varchar(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'instant',
  `digest_time` char(5) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT '08:00',
  `timezone` varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'UTC',
  `quiet_enabled` tinyint(1) NOT NULL DEFAULT '0',
  `quiet_start` char(5) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT '20:00',
  `quiet_end` char(5) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT '08:00',
  -- Bit 0 is Sunday through bit 6 Saturday.
  `quiet_days` smallint NOT NULL DEFAULT '127',
  `last_digest_at` timestamp NULL DEFAULT NULL,
  -- Email and push wait until then; the bell still fills.
  `paused_until` timestamp NULL DEFAULT NULL,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`user_id`),
  KEY `idx_hub_notification_settings_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_settings_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Records one person no longer wants to hear about, such as a task.
CREATE TABLE IF NOT EXISTS `hub_notification_mutes` (
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `app` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `subject_type` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `subject_id` bigint NOT NULL,
  `subject_title` varchar(500) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `context_label` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`user_id`,`app`,`subject_type`,`subject_id`),
  KEY `idx_hub_notification_mutes_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_mutes_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
