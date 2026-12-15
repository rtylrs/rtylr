-- Add the POS permission "See everyone's History" (`pos:history:view`).
-- Anyone who can use the Register sees their own History lines at their
-- location from the last 24 hours (decision 39). This permission widens that
-- to every register and person: held for one location it is a manager's view
-- of that location, held business wide (or by an owner or admin) it covers
-- every location.
--
-- Sensitive, since it shows what other staff did. Granted to the seeded
-- Location Manager and POS Admin roles, and backfilled onto custom POS roles
-- that can already approve cash or manage POS employees, the two manager
-- permissions a custom role can hold today. Cashier, Senior Cashier and POS
-- Viewer do not get it. migrate.sh runs the file once per database; every
-- statement is idempotent, so a rerun by hand changes nothing.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('pos:history:view', 'pos', 'view', TRUE, FALSE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'pos:history:view'
FROM authorization_roles r
WHERE r.app_id = 'pos'
  AND r.is_system = TRUE
  AND r.role_key IN ('pos.location_manager', 'pos.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT DISTINCT r.id, 'pos:history:view'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE r.app_id = 'pos'
  AND r.is_system = FALSE
  AND rp.permission_key IN ('pos:cash:approve', 'pos:employees:manage')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
