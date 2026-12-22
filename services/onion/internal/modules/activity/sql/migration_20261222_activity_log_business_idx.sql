-- The activity page filters by business, and only the owner was indexed, so it read
-- the log of every business and sorted what was left.
--
-- Safe to re-run: the index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'activity_log' AND INDEX_NAME = 'idx_activity_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE activity_log ADD INDEX idx_activity_business_created (business_id, created_at)'
);
PREPARE activity_idx_step FROM @sql;
EXECUTE activity_idx_step;
DEALLOCATE PREPARE activity_idx_step;
