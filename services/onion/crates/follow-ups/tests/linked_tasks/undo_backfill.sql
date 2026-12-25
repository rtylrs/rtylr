-- Takes the Work tasks of the backfill away again, for one business. Switch the backfill off first.
-- @tasks holds the IDs of CRM tasks, like '4011,4012'. Empty means every linked one that is older
-- than the "CRM follow-ups" project, because only the backfill links those.
SET @business = 0, @tasks = '';

DROP TEMPORARY TABLE IF EXISTS undo_backfill;
CREATE TEMPORARY TABLE undo_backfill (crm BIGINT PRIMARY KEY, work BIGINT NOT NULL, used BOOLEAN NOT NULL);
START TRANSACTION;
-- A Work task that holds anything people added stays, as an ordinary task.
INSERT INTO undo_backfill
SELECT c.id, t.id, COALESCE(t.description, '') <> '' OR COALESCE(t.decision_note, '') <> '' OR CHAR_LENGTH(t.title) > 255
    OR EXISTS (SELECT 1 FROM flow_time_logs WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM hr_time_entries WHERE task_id = t.id AND business_id = t.business_id)
    OR EXISTS (SELECT 1 FROM flow_task_comments WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_task_attachments WHERE task_id = t.id)
    OR EXISTS (SELECT 1 FROM flow_task_links WHERE task_id = t.id AND business_id = t.business_id)
    OR EXISTS (SELECT 1 FROM flow_task_field_values WHERE task_id = t.id AND business_id = t.business_id)
    OR EXISTS (SELECT 1 FROM flow_tasks sub WHERE sub.parent_task_id = t.id)
FROM crm_tasks c
JOIN flow_tasks t ON t.id = c.flow_task_id AND t.business_id = c.business_id
JOIN flow_projects p ON p.business_id = c.business_id AND p.system_key = 'crm_follow_ups'
WHERE c.business_id = @business AND IF(@tasks = '', c.created_at < p.created_at, FIND_IN_SET(c.id, @tasks))
FOR UPDATE OF t, c;
UPDATE crm_tasks c JOIN undo_backfill u ON u.crm = c.id SET c.flow_task_id = NULL, c.updated_at = c.updated_at;
DELETE x FROM flow_cycle_tasks x JOIN undo_backfill u ON u.work = x.task_id WHERE NOT u.used;
DELETE x FROM flow_cycle_carryovers x JOIN undo_backfill u ON u.work = x.task_id WHERE NOT u.used;
DELETE x FROM flow_task_client_keys x JOIN undo_backfill u ON u.work = x.task_id WHERE NOT u.used;
DELETE t FROM flow_tasks t JOIN undo_backfill u ON u.work = t.id WHERE NOT u.used;
COMMIT;
SELECT COUNT(*) unlinked, COALESCE(SUM(used), 0) kept_in_work FROM undo_backfill;
