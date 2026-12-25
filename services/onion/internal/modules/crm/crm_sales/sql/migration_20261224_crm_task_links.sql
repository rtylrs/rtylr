-- Lets a CRM task share a Work task: crm_tasks.flow_task_id is that task, and
-- crm_touchpoints.task_id is the CRM task whose completion logged the call, so one call
-- is logged once. Both stay empty until links are created.
--
-- Safe to re-run: each column is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_tasks' AND COLUMN_NAME = 'flow_task_id'
    ),
    'SELECT 1',
    'ALTER TABLE crm_tasks ADD COLUMN flow_task_id bigint DEFAULT NULL, ADD UNIQUE KEY uq_crm_tasks_flow_task (flow_task_id)'
);
PREPARE crm_task_links_step FROM @sql;
EXECUTE crm_task_links_step;
DEALLOCATE PREPARE crm_task_links_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_touchpoints' AND COLUMN_NAME = 'task_id'
    ),
    'SELECT 1',
    'ALTER TABLE crm_touchpoints ADD COLUMN task_id bigint DEFAULT NULL, ADD UNIQUE KEY uq_crm_touchpoints_biz_task (business_id, task_id)'
);
PREPARE crm_task_links_step FROM @sql;
EXECUTE crm_task_links_step;
DEALLOCATE PREPARE crm_task_links_step;
