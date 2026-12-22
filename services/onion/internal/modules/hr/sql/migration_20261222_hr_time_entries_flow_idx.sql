-- Supporting indexes for the logged minutes Flow totals per work day and per task.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_time_entries' AND INDEX_NAME = 'idx_hr_time_entries_business_work_day'
    ),
    'SELECT 1',
    'ALTER TABLE hr_time_entries ADD INDEX idx_hr_time_entries_business_work_day (business_id, work_day_id)'
);
PREPARE hr_time_entries_flow_idx_step FROM @sql;
EXECUTE hr_time_entries_flow_idx_step;
DEALLOCATE PREPARE hr_time_entries_flow_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_time_entries' AND INDEX_NAME = 'idx_hr_time_entries_task'
    ),
    'SELECT 1',
    'ALTER TABLE hr_time_entries ADD INDEX idx_hr_time_entries_task (task_id, business_id)'
);
PREPARE hr_time_entries_flow_idx_step FROM @sql;
EXECUTE hr_time_entries_flow_idx_step;
DEALLOCATE PREPARE hr_time_entries_flow_idx_step;
