-- Notifications become settable per person: snoozing a row, and copying the
-- choices people already made in Flow's own settings into the shared
-- preferences, for every business they belong to, so nobody starts hearing
-- about something they had turned off. Fresh databases get the column from
-- hub_notifications.sql and the tables from hub_notification_preferences.sql,
-- so every step below is a no-op there, and a stopped run can be retried.

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'snoozed_until'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN snoozed_until timestamp NULL DEFAULT NULL AFTER resolved_at',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

-- Only choices that differ from the built-in defaults are copied: assigned,
-- comments and mentions start on, status changes start off. INSERT IGNORE
-- keeps anything a person already set on the new page.
INSERT IGNORE INTO hub_notification_preferences (business_id, user_id, event_type, channel, enabled)
SELECT m.business_id, c.user_id, c.event_type, 'in_app', c.enabled
FROM (
    SELECT user_id, 'flow.task.assigned' AS event_type, COALESCE(task_assigned, 1) AS enabled, 1 AS built_in FROM flow_user_settings
    UNION ALL
    SELECT user_id, 'flow.task.commented', COALESCE(task_comments, 1), 1 FROM flow_user_settings
    UNION ALL
    SELECT user_id, 'flow.task.mentioned', COALESCE(mentions, 1), 1 FROM flow_user_settings
    UNION ALL
    SELECT user_id, 'flow.task.status_changed', COALESCE(status_changes, 0), 0 FROM flow_user_settings
) c
JOIN (
    SELECT id AS business_id, owner_id AS user_id FROM businesses WHERE COALESCE(is_active, TRUE) = TRUE
    UNION
    SELECT business_id, user_id FROM authorization_business_members WHERE status = 'active'
) m ON m.user_id = c.user_id
WHERE c.enabled <> c.built_in;
