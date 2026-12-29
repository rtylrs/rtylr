---
title: Departments
summary: Check the staff list before relying on team sizes.
sections:
  - salary
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - clients/app/src/modules/hr/features/departments/Departments.tsx
  - clients/app/src/modules/hr/features/departments/CreateDepartmentForm.tsx
  - clients/app/src/modules/hr/features/departments/useDepartments.ts
  - services/onion/contexts/hr-departments/src/api.rs
---

Department names can load even when the staff list for a department is unavailable. A team size of zero can therefore mean the list could not be read. Check the staff directory before treating a department as empty.
