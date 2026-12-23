-- HR is self-service. People and groups handed the HR app with no HR profile
-- were licensed but granted nothing, so every HR screen refused them, clock-in
-- included. Saving access now adds the built-in Employee profile in that case;
-- this gives it to those saved before. Anyone with an HR profile keeps exactly
-- what they have. A group can hold the same licence twice, hence DISTINCT.
-- Safe to run again.
INSERT INTO authorization_role_assignments
    (business_id, user_id, app_id, role_id, source, status, is_primary)
SELECT DISTINCT license.business_id, license.user_id, 'hr', employee.id, 'explicit', license.status, FALSE
FROM authorization_license_assignments license
JOIN authorization_roles employee
  ON employee.business_id = 0
 AND employee.app_id = 'hr'
 AND employee.role_key = 'hr.employee'
 AND employee.is_system = TRUE
 AND employee.lifecycle = 'active'
 AND employee.is_archived = FALSE
WHERE license.app_id = 'hr'
  AND license.user_id IS NOT NULL
  AND license.group_id IS NULL
  AND license.status IN ('pending', 'active')
  AND NOT EXISTS (
      SELECT 1
      FROM authorization_role_assignments profile
      WHERE profile.business_id = license.business_id
        AND profile.user_id = license.user_id
        AND profile.app_id = 'hr'
        AND profile.status IN ('pending', 'active')
  );

INSERT INTO authorization_role_assignments
    (business_id, group_id, app_id, role_id, source, status, is_primary)
SELECT DISTINCT license.business_id, license.group_id, 'hr', employee.id, 'group', 'active', FALSE
FROM authorization_license_assignments license
JOIN authorization_roles employee
  ON employee.business_id = 0
 AND employee.app_id = 'hr'
 AND employee.role_key = 'hr.employee'
 AND employee.is_system = TRUE
 AND employee.lifecycle = 'active'
 AND employee.is_archived = FALSE
WHERE license.app_id = 'hr'
  AND license.group_id IS NOT NULL
  AND license.status = 'active'
  AND NOT EXISTS (
      SELECT 1
      FROM authorization_role_assignments profile
      WHERE profile.business_id = license.business_id
        AND profile.group_id = license.group_id
        AND profile.app_id = 'hr'
        AND profile.status = 'active'
  );
