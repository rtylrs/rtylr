-- chosen_at records when a person picked their language themselves. Rows from
-- before stay NULL: their language was only the one on the screen.
-- Fresh databases get the column from hub_notification_email.sql, so this is
-- a no-op there, and a stopped run can be retried.

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notification_profiles' AND column_name = 'chosen_at'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notification_profiles ADD COLUMN chosen_at timestamp NULL DEFAULT NULL',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;
