-- The error branches deliberately reference unknown columns so drift stops migration.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_audit_log'
          AND INDEX_NAME = 'uq_pos_audit_log_history_key'
        GROUP BY INDEX_NAME
        HAVING COUNT(*) = 2 AND SUM(NON_UNIQUE) = 0
           AND GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX) = 'business_id,history_key'
           AND COUNT(SUB_PART) = 0 AND SUM(IS_VISIBLE = 'YES' AND INDEX_TYPE = 'BTREE' AND COLLATION = 'A') = 2
    ),
    'SELECT 1',
    'SELECT incompatible_uq_pos_audit_log_history_key'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
          AND COLUMN_NAME = 'history_actor_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_session_close_counts ADD COLUMN history_actor_id BIGINT NULL DEFAULT NULL'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
          AND COLUMN_NAME = 'history_branch_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_session_close_counts ADD COLUMN history_branch_id BIGINT NULL DEFAULT NULL'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
          AND COLUMN_NAME = 'history_due_at'
    ),
    'SELECT 1',
    'ALTER TABLE pos_session_close_counts ADD COLUMN history_due_at TIMESTAMP NULL DEFAULT NULL'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;

SET @sql := IF(
    (SELECT COUNT(*) FROM INFORMATION_SCHEMA.COLUMNS
     WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
       AND IS_NULLABLE = 'YES' AND COLUMN_DEFAULT IS NULL AND EXTRA = ''
       AND ((COLUMN_NAME IN ('history_actor_id','history_branch_id') AND COLUMN_TYPE = 'bigint')
         OR (COLUMN_NAME = 'history_due_at' AND COLUMN_TYPE = 'timestamp'))) = 3,
    'SELECT 1',
    'SELECT incompatible_pos_session_history_columns'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
          AND INDEX_NAME = 'idx_pos_session_history_due'
    ),
    'SELECT 1',
    'ALTER TABLE pos_session_close_counts ADD INDEX idx_pos_session_history_due (history_due_at, id)'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
          AND INDEX_NAME = 'idx_pos_session_history_due'
        GROUP BY INDEX_NAME
        HAVING COUNT(*) = 2 AND SUM(NON_UNIQUE) = 2
           AND GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX) = 'history_due_at,id'
           AND COUNT(SUB_PART) = 0 AND SUM(IS_VISIBLE = 'YES' AND INDEX_TYPE = 'BTREE' AND COLLATION = 'A') = 2
    ),
    'SELECT 1',
    'SELECT incompatible_idx_pos_session_history_due'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;
