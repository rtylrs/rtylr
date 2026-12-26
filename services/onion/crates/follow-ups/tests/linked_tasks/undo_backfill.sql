-- Takes the Work tasks of the backfill away again, for one business. Switch the backfill off first.
-- @tasks holds the IDs of CRM tasks, like '4011,4012'. Empty means every linked one that is older
-- than the "CRM follow-ups" project, because only the backfill links those.
SET @business = 0, @tasks = '';

DROP TEMPORARY TABLE IF EXISTS undo_backfill;
CREATE TEMPORARY TABLE undo_backfill (crm BIGINT PRIMARY KEY, work BIGINT NOT NULL, used BOOLEAN NOT NULL);
START TRANSACTION;
-- A Work task that holds anything CRM does not have stays, as an ordinary task. Its status and its
-- place on the board do not count: CRM knows whether it is done.
INSERT INTO undo_backfill
SELECT c.id, t.id, FALSE
    OR BINARY t.title <> BINARY c.title
    OR NOT (t.due_date <=> c.due_date)
    OR NOT (NULLIF(t.assignee_id, 0) <=> NULLIF(c.assigned_to, 0))
    OR (COALESCE(s.bucket, t.status, 'todo') IN ('done', 'cancelled')) <> (c.completed_at IS NOT NULL)
    OR COALESCE(t.description, '') <> ''
    OR COALESCE(t.decision_note, '') <> ''
    OR COALESCE(t.waiting_on, '') <> ''
    OR COALESCE(t.priority, 'none') <> 'none'
    OR COALESCE(JSON_LENGTH(t.labels), 0) > 0
    OR t.start_date IS NOT NULL
    OR COALESCE(t.estimated_hours, 0) <> 0
    OR COALESCE(t.actual_hours, 0) <> 0
    OR COALESCE(t.effort_minutes, 0) <> 0
    OR COALESCE(t.story_points, 0) <> 0
    OR t.task_type <> 'task'
    OR COALESCE(t.epic_color, '') <> ''
    OR t.epic_id IS NOT NULL
    OR t.parent_task_id IS NOT NULL
    OR COALESCE(t.archived, 0) <> 0
    OR EXISTS (SELECT 1 FROM flow_tasks sub WHERE sub.parent_task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_time_logs WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM hr_time_entries WHERE task_id = t.id AND business_id = t.business_id)
    OR EXISTS (SELECT 1 FROM flow_task_comments WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_task_attachments WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_task_links WHERE task_id = t.id AND business_id = t.business_id)
    OR EXISTS (SELECT 1 FROM flow_task_field_values WHERE task_id = t.id AND business_id = t.business_id)
    OR EXISTS (SELECT 1 FROM flow_task_dependencies WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_task_dependencies WHERE depends_on_task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_milestone_tasks WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_release_tasks WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_cycle_tasks WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_cycle_carryovers WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_task_focus_pins WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM hub_notification_follows WHERE business_id = t.business_id AND app = 'flow' AND subject_type = 'task' AND subject_id = t.id AND reason = 'manual' AND following)
FROM crm_tasks c
JOIN flow_tasks t ON t.id = c.flow_task_id AND t.business_id = c.business_id
JOIN flow_projects p ON p.business_id = c.business_id AND p.system_key = 'crm_follow_ups'
LEFT JOIN flow_statuses s ON s.id = t.status_id AND s.project_id = t.project_id
WHERE c.business_id = @business AND IF(@tasks = '', c.created_at < p.created_at, FIND_IN_SET(c.id, @tasks))
FOR UPDATE OF t, c;
UPDATE crm_tasks c JOIN undo_backfill u ON u.crm = c.id SET c.flow_task_id = NULL, c.updated_at = c.updated_at;
DELETE t FROM flow_tasks t JOIN undo_backfill u ON u.work = t.id WHERE NOT u.used;
UPDATE flow_tasks t JOIN undo_backfill u ON u.work = t.epic_id SET t.epic_id = NULL WHERE NOT u.used AND t.business_id = @business;
COMMIT;
SELECT COUNT(*) unlinked, COALESCE(SUM(used), 0) kept_in_work FROM undo_backfill;
-- Keep this list: without it, switching on again gives these follow-ups a second Work task.
SELECT crm crm_task, work kept_work_task FROM undo_backfill WHERE used ORDER BY crm;
