-- Give the exchange rate its own POS permission (`pos:rates:manage`). A rate
-- applies to the whole business, so approving cash no longer includes it.
--
-- Everyone who can change it today keeps it. Owners, admins and holders of
-- `hub:business:settings:manage` never needed a POS permission. POS Admin gets
-- the new key, and so does every custom POS role that holds `pos:cash:approve`,
-- archived ones too, since they can be restored.
--
-- Custom roles are filled only when the key is new. A second run therefore
-- never hands the rate to a role that was given cash approval alone later on.
-- One transaction keeps the key and those grants together.
START TRANSACTION;

SET @pos_rates_is_new = NOT EXISTS (
    SELECT 1 FROM authorization_permission_catalog
    WHERE permission_key = 'pos:rates:manage'
);

INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('pos:rates:manage', 'pos', 'manage', FALSE, TRUE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'pos:rates:manage'
FROM authorization_roles r
WHERE r.business_id = 0
  AND r.app_id = 'pos'
  AND r.is_system = TRUE
  AND r.role_key = 'pos.admin'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'pos:rates:manage'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE @pos_rates_is_new
  AND r.app_id = 'pos'
  AND r.is_system = FALSE
  AND rp.permission_key = 'pos:cash:approve'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

COMMIT;
