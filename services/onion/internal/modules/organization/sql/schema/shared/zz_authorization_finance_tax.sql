-- A Finance Manager sets the tax rates the business charges. The generic
-- manager grant leaves `configure` out, so the role never had it. Built-in role
-- only: roles a business made keep exactly what they were given. Safe to run
-- again.
INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:tax:configure'
FROM authorization_roles r
WHERE r.business_id = 0
  AND r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key = 'finance.manager'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
