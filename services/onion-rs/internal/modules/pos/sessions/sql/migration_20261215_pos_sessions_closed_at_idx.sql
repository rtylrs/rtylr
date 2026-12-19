-- Supporting indexes for Register Insights drawer-differences date-range queries
-- on pos_sessions filtered by business_id, optional location_id, and closed_at.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_sessions' AND INDEX_NAME = 'idx_pos_sessions_business_closed'
    ),
    'SELECT 1',
    'ALTER TABLE pos_sessions ADD INDEX idx_pos_sessions_business_closed (business_id, closed_at)'
);
PREPARE pos_sessions_closed_idx_step FROM @sql;
EXECUTE pos_sessions_closed_idx_step;
DEALLOCATE PREPARE pos_sessions_closed_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_sessions' AND INDEX_NAME = 'idx_pos_sessions_business_location_closed'
    ),
    'SELECT 1',
    'ALTER TABLE pos_sessions ADD INDEX idx_pos_sessions_business_location_closed (business_id, location_id, closed_at)'
);
PREPARE pos_sessions_closed_idx_step FROM @sql;
EXECUTE pos_sessions_closed_idx_step;
DEALLOCATE PREPARE pos_sessions_closed_idx_step;
