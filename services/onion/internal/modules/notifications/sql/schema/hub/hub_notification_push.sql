-- The browsers and installed apps a person gets pushes on. A row is a device,
-- not a business: one subscription carries every business's pushes. Rows go
-- when the person signs out there, turns push off, the push service reports
-- the subscription gone, or the account is deleted.
CREATE TABLE IF NOT EXISTS `hub_notification_push_subscriptions` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `endpoint` varchar(1024) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `endpoint_hash` char(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `p256dh` varchar(128) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `auth` varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_hub_notification_push_user_endpoint` (`user_id`,`endpoint_hash`),
  CONSTRAINT `fk_hub_notification_push_user` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
