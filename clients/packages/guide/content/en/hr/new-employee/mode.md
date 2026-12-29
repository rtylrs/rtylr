---
title: Account creation
summary: Choosing Invite link here does not send an invitation.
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

The account creation choice is not applied when you create an employee here. Choosing Invite link does not email the person or create a sign-in for them. Check whether the employee already has a team account before arranging access.
