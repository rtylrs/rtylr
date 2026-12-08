-- Add dedicated Finance bills permissions (`finance:bills:view`, `finance:bills:manage`),
-- grant them to seeded Finance roles, and backfill existing business and custom
-- Finance roles (such as Accountant) that already hold bill/expense/invoice access.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('finance:bills:view', 'finance', 'view', FALSE, FALSE),
    ('finance:bills:manage', 'finance', 'manage', FALSE, FALSE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:bills:view'
FROM authorization_roles r
WHERE r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key IN ('finance.viewer', 'finance.manager', 'finance.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:bills:manage'
FROM authorization_roles r
WHERE r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key IN ('finance.manager', 'finance.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT DISTINCT r.id, 'finance:bills:view'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE r.app_id = 'finance'
  AND r.is_system = FALSE
  AND rp.permission_key IN ('finance:accounts:view', 'finance:expenses:view', 'finance:accounts:manage')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT DISTINCT r.id, 'finance:bills:manage'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE r.app_id = 'finance'
  AND r.is_system = FALSE
  AND rp.permission_key IN ('finance:expenses:create', 'finance:invoices:create', 'finance:accounts:manage')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
