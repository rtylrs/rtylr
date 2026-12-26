-- Lists the Work tasks that an undo kept, for one business, each with the CRM task it came from. A
-- task without one was changed since, or people added it to the project themselves.
SET @business = 0;
SELECT t.id kept_work_task, c.id crm_task
FROM flow_tasks t
JOIN flow_projects p ON p.id = t.project_id AND p.business_id = t.business_id AND p.system_key = 'crm_follow_ups'
LEFT JOIN crm_tasks c ON c.business_id = t.business_id AND c.flow_task_id IS NULL
    AND c.created_at = t.created_at AND c.created_by = t.reporter_id AND BINARY c.title = BINARY LEFT(t.title, 255)
WHERE t.business_id = @business AND NOT EXISTS (SELECT 1 FROM crm_tasks l WHERE l.flow_task_id = t.id)
ORDER BY t.id;
