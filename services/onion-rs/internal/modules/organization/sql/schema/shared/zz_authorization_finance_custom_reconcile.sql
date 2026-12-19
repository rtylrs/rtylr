-- Custom finance roles that can open Reconcile because they read bank feeds or
-- accounts (an Accountant role, for example) may also match bank lines. The
-- reconciliation split gave them view only. Abed decided on 12 Dec 2026 that
-- they should match as well.
--
-- Custom roles only: the system Finance Viewer also reads accounts and must
-- stay read only. Archived roles are left alone. This backfills roles that
-- exist now; a custom role created later gets matching only when granted in
-- the role editor. Safe to run again.
INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT DISTINCT r.id, 'finance:reconciliation:manage'
FROM authorization_roles r
JOIN authorization_role_permissions rp ON rp.role_id = r.id
WHERE r.app_id = 'finance'
  AND r.is_system = FALSE
  AND r.is_archived = FALSE
  AND rp.permission_key IN ('finance:bank_feeds:view', 'finance:accounts:view')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
