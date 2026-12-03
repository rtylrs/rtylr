-- Releases of a project (T-378): a production deployment or a published
-- GitHub release of one of the project's repositories, or "Mark released" by
-- hand. Each task is released once, in the first release that included it.
-- A pull request's merge time and merge commit decide whether a deploy
-- contains it. Additive; each step is guarded so a re-run is a no-op.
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

SET @flow_github_pull_requests_merged_at_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_github_pull_requests'
      AND column_name = 'merged_at'
);
SET @flow_github_pull_requests_merged_at_sql := IF(
    @flow_github_pull_requests_merged_at_missing,
    'ALTER TABLE `flow_github_pull_requests` ADD COLUMN `merged_at` timestamp NULL DEFAULT NULL AFTER `html_url`',
    'SELECT 1'
);
PREPARE flow_github_pull_requests_merged_at_statement FROM @flow_github_pull_requests_merged_at_sql;
EXECUTE flow_github_pull_requests_merged_at_statement;
DEALLOCATE PREPARE flow_github_pull_requests_merged_at_statement;

SET @flow_github_pull_requests_merge_commit_sha_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_github_pull_requests'
      AND column_name = 'merge_commit_sha'
);
SET @flow_github_pull_requests_merge_commit_sha_sql := IF(
    @flow_github_pull_requests_merge_commit_sha_missing,
    'ALTER TABLE `flow_github_pull_requests` ADD COLUMN `merge_commit_sha` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `merged_at`',
    'SELECT 1'
);
PREPARE flow_github_pull_requests_merge_commit_sha_statement FROM @flow_github_pull_requests_merge_commit_sha_sql;
EXECUTE flow_github_pull_requests_merge_commit_sha_statement;
DEALLOCATE PREPARE flow_github_pull_requests_merge_commit_sha_statement;
