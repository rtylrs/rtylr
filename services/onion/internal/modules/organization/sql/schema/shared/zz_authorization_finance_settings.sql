-- Saving the Finance settings (invoice name, email, colour, number prefix and
-- notes) needs `finance:settings:manage`. Owners and admins always may. Finance
-- Manager and Finance Admin get it; custom roles only when a business grants it.
-- Reading the settings needs Finance access alone. Safe to run again.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('finance:settings:manage', 'finance', 'manage', FALSE, FALSE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:settings:manage'
FROM authorization_roles r
WHERE r.business_id = 0
  AND r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key IN ('finance.manager', 'finance.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
