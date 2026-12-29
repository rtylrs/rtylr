---
title: Creating a location
summary: Check the selected location after adding one.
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

Adding a location saves it separately, even if you cancel the employee form. When creation succeeds and returns a location, the form selects it for this employee. Check the location before continuing, especially if two locations have similar names.
