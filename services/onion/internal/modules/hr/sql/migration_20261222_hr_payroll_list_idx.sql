-- Supporting indexes for payroll records: a business's latest periods, one period label
-- (which rerunning payroll replaces), and the count of drafts on the HR dashboard.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_payroll_records' AND INDEX_NAME = 'idx_hr_payroll_records_business_period'
    ),
    'SELECT 1',
    'ALTER TABLE hr_payroll_records ADD INDEX idx_hr_payroll_records_business_period (business_id, period_start DESC, staff_id)'
);
PREPARE hr_payroll_list_idx_step FROM @sql;
EXECUTE hr_payroll_list_idx_step;
DEALLOCATE PREPARE hr_payroll_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_payroll_records' AND INDEX_NAME = 'idx_hr_payroll_records_business_label'
    ),
    'SELECT 1',
    'ALTER TABLE hr_payroll_records ADD INDEX idx_hr_payroll_records_business_label (business_id, period_label)'
);
PREPARE hr_payroll_list_idx_step FROM @sql;
EXECUTE hr_payroll_list_idx_step;
DEALLOCATE PREPARE hr_payroll_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_payroll_records' AND INDEX_NAME = 'idx_hr_payroll_records_business_status'
    ),
    'SELECT 1',
    'ALTER TABLE hr_payroll_records ADD INDEX idx_hr_payroll_records_business_status (business_id, status)'
);
PREPARE hr_payroll_list_idx_step FROM @sql;
EXECUTE hr_payroll_list_idx_step;
DEALLOCATE PREPARE hr_payroll_list_idx_step;
