-- A notification can ask the reader to do something (an assignment, a
-- mention, a due task). needs_action marks those rows and resolved_at records
-- when the work was handled, so they leave the "Needs you" list without being
-- deleted. The subject index serves resolving every row about one record.
-- Fresh databases get all of this from hub_notifications.sql, so every step
-- below is a no-op there, and a stopped run can be retried.

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'needs_action'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN needs_action tinyint(1) NOT NULL DEFAULT ''0'' AFTER is_read',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'resolved_at'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN resolved_at timestamp NULL DEFAULT NULL AFTER needs_action',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND index_name = 'idx_hub_notifications_subject'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD KEY idx_hub_notifications_subject (business_id, app, subject_type, subject_id)',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

-- Unread assignments, mentions and due reminders from the last 30 days still
-- need their reader, unless the task behind them is already done or
-- cancelled. Older or already-read rows stay plain history, so nobody opens
-- the bell to a "Needs you" list of last year's work.
UPDATE hub_notifications n
SET n.needs_action = TRUE
WHERE n.app = 'flow'
  AND n.event_type IN ('flow.task.assigned', 'flow.task.mentioned', 'flow.task.due_soon')
  AND n.needs_action = FALSE
  AND n.resolved_at IS NULL
  AND n.is_read = FALSE
  AND n.created_at >= CURRENT_TIMESTAMP - INTERVAL 30 DAY;

UPDATE hub_notifications n
JOIN flow_tasks t ON t.id = n.subject_id AND n.subject_type = 'task'
SET n.resolved_at = COALESCE(n.resolved_at, CURRENT_TIMESTAMP)
WHERE n.app = 'flow' AND n.needs_action = TRUE AND n.resolved_at IS NULL
  AND t.status IN ('done', 'cancelled');
