---
title: Matching leave balances
summary: Check that the employee record uses the same email.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - clients/app/src/modules/hr/shared/hooks/queries/useEmployees.ts
  - services/onion/contexts/hr-core/src/api/employees.rs
  - services/onion/contexts/hr-core/src/api.rs
  - services/onion/contexts/hr-core/src/application.rs
  - services/onion/contexts/hr-core/src/infrastructure.rs
  - clients/app/src/modules/hr/features/staff/EmployeeProfile.tsx
  - clients/app/src/modules/hr/features/leave/LeaveBalances.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - services/onion/contexts/hr-leave/src/api.rs
---

This profile looks for the first matching email among the first 100 employee records. If you have access but cannot see the balances, the matching employee may be outside that list. Check the email and the employee’s leave record before assuming there are no days left.
