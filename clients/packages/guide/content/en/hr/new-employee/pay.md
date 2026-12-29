---
title: Salary and hourly rate
summary: Check the pay basis before entering amounts.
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

Enter a positive amount for each rate you want to record. Monthly salary and hourly rate are separate amounts. The currency field requires three characters, but this form does not save a separate currency for the employee. Verify the currency before using the amounts.
