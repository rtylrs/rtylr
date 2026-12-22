-- Supporting indexes for a business's newest time entries, timesheets and overtime
-- requests.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_time_entries' AND INDEX_NAME = 'idx_hr_time_entries_business_date_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_time_entries ADD INDEX idx_hr_time_entries_business_date_created (business_id, date, created_at)'
);
PREPARE hr_time_list_idx_step FROM @sql;
EXECUTE hr_time_list_idx_step;
DEALLOCATE PREPARE hr_time_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_timesheets' AND INDEX_NAME = 'idx_hr_timesheets_business_period'
    ),
    'SELECT 1',
    'ALTER TABLE hr_timesheets ADD INDEX idx_hr_timesheets_business_period (business_id, period_start, period_end)'
);
PREPARE hr_time_list_idx_step FROM @sql;
EXECUTE hr_time_list_idx_step;
DEALLOCATE PREPARE hr_time_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_overtime_requests' AND INDEX_NAME = 'idx_hr_overtime_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_overtime_requests ADD INDEX idx_hr_overtime_business_created (business_id, created_at)'
);
PREPARE hr_time_list_idx_step FROM @sql;
EXECUTE hr_time_list_idx_step;
DEALLOCATE PREPARE hr_time_list_idx_step;
