-- Let the seeded Location Manager role refund a paid POS order
-- (`pos:orders:refund`). Until now only POS Admin and owners or admins held it,
-- so a location's manager could not hand money back for a paid order.
--
-- Refund only: approving or overriding another person's refund
-- (`pos:orders:refund:approve`, `pos:orders:refund:override`) stays with POS
-- Admin. The system role is shared by every business, so this changes the
-- Location Manager role everywhere; custom roles are left as their owners set
-- them. migrate.sh runs the file once per database; the statement is
-- idempotent, so a rerun by hand changes nothing.
INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, p.permission_key
FROM authorization_roles r
JOIN authorization_permission_catalog p
  ON p.app_id = r.app_id AND p.permission_key = 'pos:orders:refund'
WHERE r.business_id = 0
  AND r.app_id = 'pos'
  AND r.is_system = TRUE
  AND r.role_key = 'pos.location_manager'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
