-- Releases of a project (T-378): a production deployment or a published
-- GitHub release of one of the project's repositories, or "Mark released" by
-- hand. Each task is released once, in the first release that included it.
-- Additive and safe to re-run.
CREATE TABLE IF NOT EXISTS `flow_releases` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `project_id` bigint NOT NULL,
  `version` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `source` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `external_id` varchar(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  `environment` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `url` varchar(500) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `released_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `created_by` bigint NOT NULL DEFAULT 0,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_flow_releases_external` (`business_id`, `project_id`, `external_id`),
  KEY `idx_flow_releases_project` (`business_id`, `project_id`, `released_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS `flow_release_tasks` (
  `release_id` bigint NOT NULL,
  `business_id` bigint NOT NULL,
  `task_id` bigint NOT NULL,
  PRIMARY KEY (`release_id`, `task_id`),
  UNIQUE KEY `uq_flow_release_tasks_task` (`business_id`, `task_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
