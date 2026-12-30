-- The register a drawer was closed on, kept with its counts so the History line
-- written from them can name it. Counts closed before this have none.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_session_close_counts'
          AND COLUMN_NAME = 'history_terminal_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_session_close_counts ADD COLUMN history_terminal_id BIGINT NULL DEFAULT NULL'
);
PREPARE history_step FROM @sql;
EXECUTE history_step;
DEALLOCATE PREPARE history_step;
