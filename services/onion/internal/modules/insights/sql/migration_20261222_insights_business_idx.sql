-- Scheduled reports and Insights settings are read by business, but both tables
-- were only indexed by owner, so every read scanned all businesses' rows.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'insights_scheduled_reports' AND INDEX_NAME = 'idx_scheduled_reports_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE insights_scheduled_reports ADD INDEX idx_scheduled_reports_business_created (business_id, created_at, id)'
);
PREPARE insights_business_idx_step FROM @sql;
EXECUTE insights_business_idx_step;
DEALLOCATE PREPARE insights_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'insights_settings' AND INDEX_NAME = 'idx_insights_settings_business'
    ),
    'SELECT 1',
    'ALTER TABLE insights_settings ADD INDEX idx_insights_settings_business (business_id)'
);
PREPARE insights_business_idx_step FROM @sql;
EXECUTE insights_business_idx_step;
DEALLOCATE PREPARE insights_business_idx_step;
