-- When a History line is flagged. NULL keeps the built-in limits.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_business_settings'
          AND COLUMN_NAME = 'register_flag_limits'
    ),
    'SELECT 1',
    'ALTER TABLE pos_business_settings ADD COLUMN register_flag_limits JSON NULL'
);
PREPARE register_flag_limits_step FROM @sql;
EXECUTE register_flag_limits_step;
DEALLOCATE PREPARE register_flag_limits_step;
