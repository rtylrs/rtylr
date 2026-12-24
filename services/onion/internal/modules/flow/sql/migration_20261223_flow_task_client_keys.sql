-- The New task form sends a key it generates once per submit. A create sent twice with the same
-- key (a double click, or a request the network or a proxy repeated) must return the first task
-- instead of adding a copy, so the key is stored with the task and unique within its business.
-- Tasks made without a key keep NULL, which the unique index allows any number of times.
--
-- Safe to re-run: the column and the index are each added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_tasks' AND COLUMN_NAME = 'client_key'
    ),
    'SELECT 1',
    'ALTER TABLE flow_tasks ADD COLUMN client_key varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL'
);
PREPARE flow_task_client_key_step FROM @sql;
EXECUTE flow_task_client_key_step;
DEALLOCATE PREPARE flow_task_client_key_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_tasks' AND INDEX_NAME = 'uk_flow_tasks_business_client_key'
    ),
    'SELECT 1',
    'ALTER TABLE flow_tasks ADD UNIQUE KEY uk_flow_tasks_business_client_key (business_id, client_key)'
);
PREPARE flow_task_client_key_step FROM @sql;
EXECUTE flow_task_client_key_step;
DEALLOCATE PREPARE flow_task_client_key_step;
