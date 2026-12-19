-- The Employee role is self-service, and requesting leave is part of that. The
-- generic grant gives Employee only `view` actions, so it never had
-- `hr:time_off:request` (a `create` action) and people with only this role
-- could not see or use Leave, Overtime or the HR Calendar.
--
-- A requester sees only their own requests; colleagues' notes and rejection
-- reasons stay hidden on the calendar. Approving stays with HR Manager and HR
-- Admin. Safe to run again.
INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'hr:time_off:request'
FROM authorization_roles r
WHERE r.app_id = 'hr'
  AND r.is_system = TRUE
  AND r.role_key = 'hr.employee'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);
