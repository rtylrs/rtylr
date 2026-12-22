-- The menu analytics summary covers all locations by default. The existing index
-- has the location before the date, so it read every event the business ever had.
--
-- Safe to re-run: the index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hub_menu_events' AND INDEX_NAME = 'idx_hub_menu_events_biz_time'
    ),
    'SELECT 1',
    'ALTER TABLE hub_menu_events ADD INDEX idx_hub_menu_events_biz_time (business_id, created_at, event_type, location_id)'
);
PREPARE menu_events_idx_step FROM @sql;
EXECUTE menu_events_idx_step;
DEALLOCATE PREPARE menu_events_idx_step;
