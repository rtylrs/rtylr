-- The language a person reads RTYLR in, so emails and pushes written on the
-- server match the Portal. chosen_at is set when the person picked it
-- themselves. One row per account; it goes with the account.
CREATE TABLE IF NOT EXISTS `hub_notification_profiles` (
  `user_id` bigint NOT NULL,
  `language` varchar(8) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'en',
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  `chosen_at` timestamp NULL DEFAULT NULL,
  PRIMARY KEY (`user_id`),
  CONSTRAINT `fk_hub_notification_profiles_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- One-click "stop emails like this" links. Only the SHA-256 of the random
-- token is kept, so a database read cannot be turned into working links.
CREATE TABLE IF NOT EXISTS `hub_notification_unsubscribe_tokens` (
  `token_hash` char(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `event_type` varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`token_hash`),
  KEY `idx_hub_notification_unsubscribe_created` (`created_at`),
  KEY `idx_hub_notification_unsubscribe_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_unsubscribe_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
