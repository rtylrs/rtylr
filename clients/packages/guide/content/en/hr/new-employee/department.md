---
title: Creating a department
summary: A new department is saved separately from the employee.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/shared/hooks/queries/useEmployees.ts
  - services/onion/contexts/hr-core/src/api/employees.rs
  - services/onion/contexts/hr-core/src/api.rs
  - services/onion/contexts/hr-core/src/application.rs
  - services/onion/contexts/hr-core/src/infrastructure.rs
  - clients/app/src/modules/hr/features/employees/NewEmployee.tsx
  - clients/app/src/shared/hooks/queries/useTeam.ts
  - clients/app/src/modules/hr/shared/schemas/employeeSchema.ts
  - clients/app/src/modules/hr/features/departments/CreateDepartmentForm.tsx
  - clients/app/src/modules/hr/features/departments/useDepartments.ts
  - services/onion/contexts/hr-departments/src/api.rs
  - clients/app/src/modules/hr/features/employees/CreateLocationForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLocations.ts
  - services/onion/contexts/hr-core/src/api/organizations.rs
---

Check the list first. Creating a department saves it for the business, even if you leave the employee form without submitting it. After creating a department, select it in the employee form and check the selection before continuing.
