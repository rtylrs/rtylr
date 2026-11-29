-- Pause notifications: email and push wait until paused_until; the bell still
-- fills. Fresh databases get the column from hub_notification_preferences.sql,
-- so this is a no-op there, and a stopped run can be retried.

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notification_settings' AND column_name = 'paused_until') = 0,
    'ALTER TABLE hub_notification_settings ADD COLUMN paused_until timestamp NULL DEFAULT NULL AFTER last_digest_at', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;
