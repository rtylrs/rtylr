-- Supporting indexes for a business's latest shifts, one person's shifts by date
-- (which clocking in and out also updates), and the weekly roster.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shifts' AND INDEX_NAME = 'idx_hr_shifts_business_date_start'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shifts ADD INDEX idx_hr_shifts_business_date_start (business_id, date DESC, start_time, name)'
);
PREPARE hr_shifts_list_idx_step FROM @sql;
EXECUTE hr_shifts_list_idx_step;
DEALLOCATE PREPARE hr_shifts_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shifts' AND INDEX_NAME = 'idx_hr_shifts_business_staff_date'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shifts ADD INDEX idx_hr_shifts_business_staff_date (business_id, staff_id, date)'
);
PREPARE hr_shifts_list_idx_step FROM @sql;
EXECUTE hr_shifts_list_idx_step;
DEALLOCATE PREPARE hr_shifts_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_shift_assignments' AND INDEX_NAME = 'idx_hr_shift_assignments_business_date'
    ),
    'SELECT 1',
    'ALTER TABLE hr_shift_assignments ADD INDEX idx_hr_shift_assignments_business_date (business_id, date, employee_id)'
);
PREPARE hr_shifts_list_idx_step FROM @sql;
EXECUTE hr_shifts_list_idx_step;
DEALLOCATE PREPARE hr_shifts_list_idx_step;
