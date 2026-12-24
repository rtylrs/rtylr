-- Marks a project the product owns, at most one per business and key. The first key is
-- crm_follow_ups. Ordinary projects keep it empty.
--
-- Safe to re-run: the column is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'flow_projects' AND COLUMN_NAME = 'system_key'
    ),
    'SELECT 1',
    'ALTER TABLE flow_projects ADD COLUMN system_key varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL, ADD UNIQUE KEY uq_flow_projects_business_system_key (business_id, system_key)'
);
PREPARE flow_project_system_key_step FROM @sql;
EXECUTE flow_project_system_key_step;
DEALLOCATE PREPARE flow_project_system_key_step;
