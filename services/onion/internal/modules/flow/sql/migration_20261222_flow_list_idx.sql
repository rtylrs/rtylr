-- Supporting indexes for Flow workspace, label, cycle, milestone and project lists,
-- which had to read the whole table because nothing covered their filters, and
-- for the pull request and task link lookups each GitHub webhook makes.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_workspaces' AND INDEX_NAME = 'idx_flow_workspaces_business'
    ),
    'SELECT 1',
    'ALTER TABLE flow_workspaces ADD INDEX idx_flow_workspaces_business (business_id)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_labels' AND INDEX_NAME = 'idx_flow_labels_workspace_name'
    ),
    'SELECT 1',
    'ALTER TABLE flow_labels ADD INDEX idx_flow_labels_workspace_name (workspace_id, name)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_labels' AND INDEX_NAME = 'idx_flow_labels_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE flow_labels ADD INDEX idx_flow_labels_business_name (business_id, name)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_cycles' AND INDEX_NAME = 'idx_flow_cycles_workspace_start'
    ),
    'SELECT 1',
    'ALTER TABLE flow_cycles ADD INDEX idx_flow_cycles_workspace_start (workspace_id, start_date)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_milestones' AND INDEX_NAME = 'idx_flow_milestones_workspace_due'
    ),
    'SELECT 1',
    'ALTER TABLE flow_milestones ADD INDEX idx_flow_milestones_workspace_due (workspace_id, due_date)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_milestones' AND INDEX_NAME = 'idx_flow_milestones_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE flow_milestones ADD INDEX idx_flow_milestones_business_created (business_id, created_at)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_milestone_tasks' AND INDEX_NAME = 'idx_flow_milestone_tasks_task'
    ),
    'SELECT 1',
    'ALTER TABLE flow_milestone_tasks ADD INDEX idx_flow_milestone_tasks_task (task_id)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_projects' AND INDEX_NAME = 'idx_flow_projects_business_creator'
    ),
    'SELECT 1',
    'ALTER TABLE flow_projects ADD INDEX idx_flow_projects_business_creator (business_id, created_by)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_project_members' AND INDEX_NAME = 'idx_flow_project_members_user'
    ),
    'SELECT 1',
    'ALTER TABLE flow_project_members ADD INDEX idx_flow_project_members_user (user_id, project_id)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_task_links' AND INDEX_NAME = 'idx_flow_task_links_business_ref'
    ),
    'SELECT 1',
    'ALTER TABLE flow_task_links ADD INDEX idx_flow_task_links_business_ref (business_id, ref)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_github_pull_requests' AND INDEX_NAME = 'idx_flow_github_pull_requests_head'
    ),
    'SELECT 1',
    'ALTER TABLE flow_github_pull_requests ADD INDEX idx_flow_github_pull_requests_head (business_id, repository_id, head_sha)'
);
PREPARE flow_list_idx_step FROM @sql;
EXECUTE flow_list_idx_step;
DEALLOCATE PREPARE flow_list_idx_step;
