-- GitHub deployments and bot-posted preview links (T-377), kept current by the
-- deployment, deployment_status and issue_comment webhooks. A deployment joins
-- to a pull request through its commit; a bot comment through the pull request
-- number. source_updated_at is a bot comment's own edit time. Rows not touched
-- for 30 days are pruned.
-- Additive and safe to re-run.
CREATE TABLE IF NOT EXISTS `flow_github_deployments` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `repository_id` bigint NOT NULL,
  `external_id` varchar(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `source` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `sha` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `ref` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `pr_number` int NOT NULL DEFAULT 0,
  `environment` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `production` tinyint(1) NOT NULL DEFAULT 0,
  `state` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'building',
  `url` varchar(2048) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `log_url` varchar(2048) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '',
  `source_updated_at` timestamp NULL DEFAULT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_flow_github_deployments_external` (`business_id`, `repository_id`, `external_id`),
  KEY `idx_flow_github_deployments_sha` (`business_id`, `repository_id`, `sha`),
  KEY `idx_flow_github_deployments_pr` (`business_id`, `repository_id`, `pr_number`),
  KEY `idx_flow_github_deployments_updated` (`business_id`, `repository_id`, `updated_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
