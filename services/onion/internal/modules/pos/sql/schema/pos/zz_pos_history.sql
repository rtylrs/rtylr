-- Turns pos_audit_log into the POS History: one append-only line per event,
-- written only by the server (see the CREATE in v2_schema.sql). A line records
-- the session, the PIN employee and the device login behind it, a reason and
-- note, the record before and after, and the earlier line it corrects. Lines
-- are never updated or deleted. history_key makes a retried write land once
-- per business. Every step is guarded so a stopped run can be retried.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'session_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `session_id` bigint DEFAULT NULL AFTER `terminal_id`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'pos_user_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `pos_user_id` bigint DEFAULT NULL AFTER `employee_id`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'recorded_by_user_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `recorded_by_user_id` bigint DEFAULT NULL AFTER `pos_user_id`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'reason'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `reason` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `details`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'note'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `note` varchar(1000) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `reason`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'before_state'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `before_state` json DEFAULT NULL AFTER `note`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'after_state'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `after_state` json DEFAULT NULL AFTER `before_state`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'corrects_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `corrects_id` bigint DEFAULT NULL AFTER `after_state`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND COLUMN_NAME = 'history_key'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD COLUMN `history_key` varchar(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `corrects_id`'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND INDEX_NAME = 'uq_pos_audit_log_history_key'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD UNIQUE KEY `uq_pos_audit_log_history_key` (`business_id`,`history_key`)'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND INDEX_NAME = 'idx_pos_audit_log_register'
    ),
    'SELECT 1',
    'ALTER TABLE pos_audit_log ADD KEY `idx_pos_audit_log_register` (`business_id`,`branch_id`,`created_at`)'
);
PREPARE pos_history_step FROM @sql;
EXECUTE pos_history_step;
DEALLOCATE PREPARE pos_history_step;
