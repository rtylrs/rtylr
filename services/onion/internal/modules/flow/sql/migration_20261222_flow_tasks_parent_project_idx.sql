-- Lists of top-level tasks ask for "no parent, in this project". The index on the parent alone
-- holds the top-level tasks of every business together, and MySQL often picked it and read them
-- all once per project. With the project added, the same choice reads only that project's tasks.
--
-- Safe to re-run: the index is replaced only while it does not cover the project.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_tasks' AND INDEX_NAME = 'idx_flow_tasks_parent' AND SEQ_IN_INDEX = 2
    ),
    'SELECT 1',
    IF(
        EXISTS (
            SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
            WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_tasks' AND INDEX_NAME = 'idx_flow_tasks_parent'
        ),
        'ALTER TABLE flow_tasks DROP INDEX idx_flow_tasks_parent, ADD INDEX idx_flow_tasks_parent (parent_task_id, project_id)',
        'ALTER TABLE flow_tasks ADD INDEX idx_flow_tasks_parent (parent_task_id, project_id)'
    )
);
PREPARE flow_tasks_parent_idx_step FROM @sql;
EXECUTE flow_tasks_parent_idx_step;
DEALLOCATE PREPARE flow_tasks_parent_idx_step;
