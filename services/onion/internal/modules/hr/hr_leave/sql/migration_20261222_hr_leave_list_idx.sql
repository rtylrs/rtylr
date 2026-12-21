-- Supporting indexes for a business's newest leave and time off requests.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_leave_requests' AND INDEX_NAME = 'idx_hr_leave_requests_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_leave_requests ADD INDEX idx_hr_leave_requests_business_created (business_id, created_at)'
);
PREPARE hr_leave_list_idx_step FROM @sql;
EXECUTE hr_leave_list_idx_step;
DEALLOCATE PREPARE hr_leave_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_time_off_requests' AND INDEX_NAME = 'idx_hr_time_off_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_time_off_requests ADD INDEX idx_hr_time_off_business_created (business_id, created_at)'
);
PREPARE hr_leave_list_idx_step FROM @sql;
EXECUTE hr_leave_list_idx_step;
DEALLOCATE PREPARE hr_leave_list_idx_step;
