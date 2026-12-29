-- Narrow alternatives to the existing full menu and branding grants.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('menu:items:edit', 'menu', 'edit', FALSE, FALSE),
    ('menu:categories:edit', 'menu', 'edit', FALSE, FALSE),
    ('menu:media:edit', 'menu', 'edit', FALSE, FALSE)
ON DUPLICATE KEY UPDATE action = VALUES(action);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, p.permission_key
FROM authorization_roles r
JOIN authorization_permission_catalog p ON p.app_id = r.app_id
WHERE r.business_id = 0 AND r.is_system = TRUE AND r.app_id = 'menu'
  AND r.role_key IN ('menu.admin', 'menu.manager')
  AND p.permission_key IN ('menu:items:edit', 'menu:categories:edit', 'menu:media:edit')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
