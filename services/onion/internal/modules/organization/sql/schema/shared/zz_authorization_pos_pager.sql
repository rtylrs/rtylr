-- Add the Rennili board settings permission (`pos:pager:manage`) so cafe
-- managers with POS Admin (or any custom POS role granted this key in Dash)
-- can turn the pager on and change board settings without requiring business
-- owner or admin status. Turning the pager on publishes the venue name and logo
-- on a public page, so it is marked high risk.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('pos:pager:manage', 'pos', 'manage', FALSE, TRUE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'pos:pager:manage'
FROM authorization_roles r
WHERE r.app_id = 'pos'
  AND r.is_system = TRUE
  AND r.role_key = 'pos.admin'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
