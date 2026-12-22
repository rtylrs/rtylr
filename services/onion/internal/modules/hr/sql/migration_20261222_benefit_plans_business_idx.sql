-- The benefit plan list filters by business and sorts by name, but the table had
-- no index beyond its primary key.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_benefit_plans' AND INDEX_NAME = 'idx_hr_benefit_plans_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE hr_benefit_plans ADD INDEX idx_hr_benefit_plans_business_name (business_id, name)'
);
PREPARE benefit_plans_idx_step FROM @sql;
EXECUTE benefit_plans_idx_step;
DEALLOCATE PREPARE benefit_plans_idx_step;
