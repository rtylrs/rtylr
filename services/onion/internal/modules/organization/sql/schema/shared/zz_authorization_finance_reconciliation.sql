-- Split Finance reconciliation into view and manage. Viewing the screen needs
-- `finance:reconciliation:view`; matching a bank line needs
-- `finance:reconciliation:manage`, which stays high risk.
--
-- Finance Manager gets both: reconciling is part of managing finance
-- operations, and the generic manager grant skips every high-risk `manage`
-- action, which is why the role never had it. Finance Viewer and Admin get view.
-- Custom roles (an Accountant role, for example) get view when they can already
-- read bank lines or accounts, and nothing more: matching stays an explicit
-- grant. Every role that already holds manage also gets view, so no one loses
-- the screen. Safe to run again.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('finance:reconciliation:view', 'finance', 'view', FALSE, FALSE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:reconciliation:view'
FROM authorization_roles r
WHERE r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key IN ('finance.viewer', 'finance.manager', 'finance.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'finance:reconciliation:manage'
FROM authorization_roles r
WHERE r.app_id = 'finance'
  AND r.is_system = TRUE
  AND r.role_key IN ('finance.manager', 'finance.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT DISTINCT r.id, 'finance:reconciliation:view'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE r.app_id = 'finance'
  AND rp.permission_key IN (
      'finance:reconciliation:manage', 'finance:bank_feeds:view', 'finance:accounts:view'
  )
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
