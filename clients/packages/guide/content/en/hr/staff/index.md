---
title: Staff directory
summary: Search by name or role and check the employment filter.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - clients/app/src/modules/hr/features/staff/Staff.tsx
  - clients/app/src/modules/hr/features/employees/NewEmployee.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useEmployees.ts
---

The search applies to the loaded staff list and the selected employment type. If you cannot find someone, clear the search and check all employment types. If you can manage staff, the invitation button opens the new employee form. Opening it does not send an invitation.
