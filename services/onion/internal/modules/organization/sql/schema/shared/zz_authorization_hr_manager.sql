-- Grant Dash HR Manager the approval, scheduling, and employee-management
-- permissions needed to run HR operations without relying on HR-internal roles.
INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, p.permission_key
FROM authorization_roles r
JOIN authorization_permission_catalog p
  ON p.app_id = r.app_id
 AND p.permission_key IN ('hr:time_off:approve', 'hr:schedules:manage', 'hr:employees:manage')
WHERE r.app_id = 'hr'
  AND r.role_key = 'hr.manager'
  AND r.is_system = TRUE
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
