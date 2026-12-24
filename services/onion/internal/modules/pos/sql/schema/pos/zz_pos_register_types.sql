-- NULL preserves the original picker. An empty array means all types are off.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_business_settings'
          AND COLUMN_NAME = 'register_types'
    ),
    'SELECT 1',
    'ALTER TABLE pos_business_settings ADD COLUMN register_types JSON NULL'
);
PREPARE register_types_step FROM @sql;
EXECUTE register_types_step;
DEALLOCATE PREPARE register_types_step;
