---
title: Linking a team member
summary: Choose the existing account that belongs to this employee.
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

Select an active team member to link their account to the employee record. Accounts already linked to an employee may be unavailable. Changing pages resets the selection. Check it before submitting, or choose No linked account to create an unlinked record.
