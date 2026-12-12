-- Add the POS "Use the Register" permission (`pos:register:use`). Whoever holds
-- it can record any Register entry the business has turned on (drop, paid out,
-- paid in) from the POS alone. It is not high risk: any cashier records, and a
-- manager reviews every entry afterwards.
--
-- Granted to every seeded POS role that sells at the till, and backfilled onto
-- custom POS roles that could already record a cash movement, so no one who
-- can record cash today loses that on deploy. This widens such a role on
-- purpose: one that could record only drops, say, can now record paid ins and
-- paid outs too, because the Register is one permission (decision 24) and
-- every entry waits for a manager's review. migrate.sh records the file and
-- runs it once per database; every statement is still idempotent, so a rerun
-- by hand changes nothing.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('pos:register:use', 'pos', 'create', FALSE, FALSE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'pos:register:use'
FROM authorization_roles r
WHERE r.app_id = 'pos'
  AND r.is_system = TRUE
  AND r.role_key IN ('pos.cashier', 'pos.senior_cashier', 'pos.location_manager', 'pos.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT DISTINCT r.id, 'pos:register:use'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE r.app_id = 'pos'
  AND r.is_system = FALSE
  AND rp.permission_key IN ('pos:cash:drop', 'pos:cash:pickup', 'pos:cash:approve')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
