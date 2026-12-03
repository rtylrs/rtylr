-- Release changelogs (T-382): the edited internal and client versions saved on
-- a release, and tasks left out of the client version. Additive, and each
-- step is guarded so a re-run is a no-op.
SET @flow_releases_changelog_internal_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_releases'
      AND column_name = 'changelog_internal'
);
SET @flow_releases_changelog_internal_sql := IF(
    @flow_releases_changelog_internal_missing,
    'ALTER TABLE `flow_releases` ADD COLUMN `changelog_internal` mediumtext CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `created_by`',
    'SELECT 1'
);
PREPARE flow_releases_changelog_internal_statement FROM @flow_releases_changelog_internal_sql;
EXECUTE flow_releases_changelog_internal_statement;
DEALLOCATE PREPARE flow_releases_changelog_internal_statement;

SET @flow_releases_changelog_client_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_releases'
      AND column_name = 'changelog_client'
);
SET @flow_releases_changelog_client_sql := IF(
    @flow_releases_changelog_client_missing,
    'ALTER TABLE `flow_releases` ADD COLUMN `changelog_client` mediumtext CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `changelog_internal`',
    'SELECT 1'
);
PREPARE flow_releases_changelog_client_statement FROM @flow_releases_changelog_client_sql;
EXECUTE flow_releases_changelog_client_statement;
DEALLOCATE PREPARE flow_releases_changelog_client_statement;

SET @flow_releases_changelog_language_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_releases'
      AND column_name = 'changelog_language'
);
SET @flow_releases_changelog_language_sql := IF(
    @flow_releases_changelog_language_missing,
    'ALTER TABLE `flow_releases` ADD COLUMN `changelog_language` varchar(8) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT ''en'' AFTER `changelog_client`',
    'SELECT 1'
);
PREPARE flow_releases_changelog_language_statement FROM @flow_releases_changelog_language_sql;
EXECUTE flow_releases_changelog_language_statement;
DEALLOCATE PREPARE flow_releases_changelog_language_statement;

SET @flow_releases_changelog_updated_at_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_releases'
      AND column_name = 'changelog_updated_at'
);
SET @flow_releases_changelog_updated_at_sql := IF(
    @flow_releases_changelog_updated_at_missing,
    'ALTER TABLE `flow_releases` ADD COLUMN `changelog_updated_at` timestamp NULL DEFAULT NULL AFTER `changelog_language`',
    'SELECT 1'
);
PREPARE flow_releases_changelog_updated_at_statement FROM @flow_releases_changelog_updated_at_sql;
EXECUTE flow_releases_changelog_updated_at_statement;
DEALLOCATE PREPARE flow_releases_changelog_updated_at_statement;

SET @flow_release_tasks_internal_only_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'flow_release_tasks'
      AND column_name = 'internal_only'
);
SET @flow_release_tasks_internal_only_sql := IF(
    @flow_release_tasks_internal_only_missing,
    'ALTER TABLE `flow_release_tasks` ADD COLUMN `internal_only` tinyint(1) NOT NULL DEFAULT 0 AFTER `task_id`',
    'SELECT 1'
);
PREPARE flow_release_tasks_internal_only_statement FROM @flow_release_tasks_internal_only_sql;
EXECUTE flow_release_tasks_internal_only_statement;
DEALLOCATE PREPARE flow_release_tasks_internal_only_statement;
