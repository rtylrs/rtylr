-- Record who decided how a shift ended: 'auto' from clock-in times, or a manager.
-- The date index is for the job, which looks at the last days of every business.
--
-- Safe to re-run: each column and the index are added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shift_assignments' AND COLUMN_NAME = 'outcome_source'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shift_assignments ADD COLUMN outcome_source VARCHAR(10) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL'
);
PREPARE hr_shift_outcomes_step FROM @sql;
EXECUTE hr_shift_outcomes_step;
DEALLOCATE PREPARE hr_shift_outcomes_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shift_assignments' AND COLUMN_NAME = 'outcome_by'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shift_assignments ADD COLUMN outcome_by BIGINT DEFAULT NULL'
);
PREPARE hr_shift_outcomes_step FROM @sql;
EXECUTE hr_shift_outcomes_step;
DEALLOCATE PREPARE hr_shift_outcomes_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shift_assignments' AND COLUMN_NAME = 'outcome_at'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shift_assignments ADD COLUMN outcome_at TIMESTAMP NULL DEFAULT NULL'
);
PREPARE hr_shift_outcomes_step FROM @sql;
EXECUTE hr_shift_outcomes_step;
DEALLOCATE PREPARE hr_shift_outcomes_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shift_assignments' AND INDEX_NAME = 'idx_hr_shift_assignments_date'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shift_assignments ADD INDEX idx_hr_shift_assignments_date (date)'
);
PREPARE hr_shift_outcomes_step FROM @sql;
EXECUTE hr_shift_outcomes_step;
DEALLOCATE PREPARE hr_shift_outcomes_step;
