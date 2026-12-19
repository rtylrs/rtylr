-- Who hears about what, beyond the events themselves.

-- Records a person follows or stopped following. following = FALSE keeps an
-- explicit "Unfollow" so being involved again later does not undo it.
CREATE TABLE IF NOT EXISTS `hub_notification_follows` (
  `business_id` bigint NOT NULL,
  `app` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `subject_type` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `subject_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `following` tinyint(1) NOT NULL DEFAULT '1',
  -- manual, or why it was followed automatically: assignee, commenter, mentioned.
  `reason` varchar(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`app`,`subject_type`,`subject_id`,`user_id`),
  KEY `idx_hub_notification_follows_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_follows_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- A person's level for a container such as a project: all, mentions or mute.
-- No row means their normal settings.
CREATE TABLE IF NOT EXISTS `hub_notification_levels` (
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `app` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `scope_type` varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `scope_id` bigint NOT NULL,
  `level` varchar(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`user_id`,`app`,`scope_type`,`scope_id`),
  KEY `idx_hub_notification_levels_scope` (`business_id`,`app`,`scope_type`,`scope_id`),
  KEY `idx_hub_notification_levels_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_levels_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Words or phrases a person wants to hear about.
CREATE TABLE IF NOT EXISTS `hub_notification_keywords` (
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `keyword` varchar(60) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`user_id`,`keyword`),
  KEY `idx_hub_notification_keywords_user` (`user_id`),
  CONSTRAINT `fk_hub_notification_keywords_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- People whose assignments and mentions reach someone even in quiet hours or
-- a pause.
CREATE TABLE IF NOT EXISTS `hub_notification_important_people` (
  `business_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `person_id` bigint NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`,`user_id`,`person_id`),
  KEY `idx_hub_notification_important_user` (`user_id`),
  KEY `idx_hub_notification_important_person` (`person_id`),
  CONSTRAINT `fk_hub_notification_important_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE,
  CONSTRAINT `fk_hub_notification_important_person` FOREIGN KEY (`person_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
