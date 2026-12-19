-- Email for notifications: each row records whether it shows in the app,
-- whether email was wanted and when it is due, and when it went out; the
-- daily summary remembers when it last ran. Fresh databases get the columns
-- from the schema files, so each step below is a no-op there, and a stopped
-- run can be retried.

SET @hub_notif_add := 'ALTER TABLE hub_notifications ADD COLUMN show_in_app tinyint(1) NOT NULL DEFAULT 1 AFTER snoozed_until';
SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'show_in_app') = 0,
    @hub_notif_add, 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_add := 'ALTER TABLE hub_notifications ADD COLUMN email_wanted tinyint(1) NOT NULL DEFAULT 0 AFTER show_in_app';
SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'email_wanted') = 0,
    @hub_notif_add, 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_add := 'ALTER TABLE hub_notifications ADD COLUMN email_due_at timestamp NULL DEFAULT NULL AFTER email_wanted';
SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'email_due_at') = 0,
    @hub_notif_add, 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_add := 'ALTER TABLE hub_notifications ADD COLUMN emailed_at timestamp NULL DEFAULT NULL AFTER email_due_at';
SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'emailed_at') = 0,
    @hub_notif_add, 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND index_name = 'idx_hub_notifications_email_due') = 0,
    'ALTER TABLE hub_notifications ADD KEY idx_hub_notifications_email_due (email_due_at)', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notification_settings' AND column_name = 'last_digest_at') = 0,
    'ALTER TABLE hub_notification_settings ADD COLUMN last_digest_at timestamp NULL DEFAULT NULL AFTER quiet_days', 'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;
