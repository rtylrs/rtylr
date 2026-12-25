-- A purchase order's history reads the log of one entity, and only the business and
-- time were indexed, so it scanned the whole business log.
--
-- Safe to re-run: the index is added only when absent.

-- Online, but it still briefly needs the table to itself: give up after 30 seconds
-- instead of queueing every activity insert behind a long transaction. Re-run it then.
SET SESSION lock_wait_timeout = 30;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'activity_log' AND INDEX_NAME = 'idx_activity_entity'
    ),
    'SELECT 1',
    'ALTER TABLE activity_log ADD INDEX idx_activity_entity (business_id, entity_type, entity_id, created_at), ALGORITHM=INPLACE, LOCK=NONE'
);
PREPARE activity_entity_idx_step FROM @sql;
EXECUTE activity_entity_idx_step;
DEALLOCATE PREPARE activity_entity_idx_step;
