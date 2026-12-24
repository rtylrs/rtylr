-- Existing accrued balances do not say whether carryover was already included.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_leave_balances'
            AND COLUMN_NAME = 'carryover_applied'
    ),
    'SELECT 1',
    'ALTER TABLE hr_leave_balances ADD COLUMN carryover_applied BOOLEAN DEFAULT NULL'
);
PREPARE stmt FROM @sql;
EXECUTE stmt;
DEALLOCATE PREPARE stmt;
