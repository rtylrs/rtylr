-- Push for notifications: each row records whether its reader wants it pushed,
-- when the push is due and when it went out. Fresh databases get the columns
-- from hub_notifications.sql, so each step is a no-op there, and a stopped run
-- can be retried.

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'push_wanted') = 0,
    'ALTER TABLE hub_notifications ADD COLUMN push_wanted tinyint(1) NOT NULL DEFAULT 0 AFTER emailed_at', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'push_due_at') = 0,
    'ALTER TABLE hub_notifications ADD COLUMN push_due_at timestamp NULL DEFAULT NULL AFTER push_wanted', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'pushed_at') = 0,
    'ALTER TABLE hub_notifications ADD COLUMN pushed_at timestamp NULL DEFAULT NULL AFTER push_due_at', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND index_name = 'idx_hub_notifications_push_due') = 0,
    'ALTER TABLE hub_notifications ADD KEY idx_hub_notifications_push_due (push_due_at)', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;
