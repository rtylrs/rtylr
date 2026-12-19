-- Only the business owner was ever given an HR role (the system HR Admin role,
-- at onboarding). Every other employee held none, and because role permissions
-- are the only source of HR access they were refused the company directory
-- even where the business had turned it on.
--
-- Gives each employee who holds no HR role the system Employee role of their
-- own business. A business without that role is skipped, and an employee who
-- already holds any role is never touched, which makes the statement safe to
-- re-run.
INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id)
SELECT employee.business_id, employee.business_id, employee.id, default_role.id
FROM hr_employees AS employee
JOIN hr_roles AS default_role
  ON default_role.business_id = employee.business_id
 AND default_role.name = 'Employee'
 AND default_role.is_system = TRUE
WHERE employee.business_id > 0
  AND NOT EXISTS (
      SELECT 1
      FROM hr_employee_roles AS existing
      WHERE existing.business_id = employee.business_id
        AND existing.employee_id = employee.id
  );
