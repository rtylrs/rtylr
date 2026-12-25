-- How one person set up one view of one project (the board, the list columns, the list grouping),
-- so the view follows them to every device. One row per person, business, project and view: a
-- shared row would let two devices overwrite each other's changes to different projects.
--
-- Safe to re-run: the table is created only when absent. Older servers never read it.

CREATE TABLE IF NOT EXISTS `flow_project_view_settings` (
  `user_id` bigint NOT NULL,
  `business_id` bigint NOT NULL,
  `project_id` bigint NOT NULL,
  `view` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `settings_json` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`user_id`, `business_id`, `project_id`, `view`),
  KEY `idx_flow_project_view_settings_project` (`project_id`, `business_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
