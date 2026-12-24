-- A Finance Manager approves and rejects expenses, and confirms or corrects the
-- ones paid from the Register. The generic manager grant leaves the `approve`
-- action out, so the built-in role never had `finance:expenses:approve` and saw
-- only Delete on a pending expense. Built-in role only: roles a business made
-- keep exactly what they were given. Safe to run again.
INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:expenses:approve'
FROM authorization_roles r
WHERE r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key = 'finance.manager'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
