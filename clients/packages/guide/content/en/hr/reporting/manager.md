---
title: Changing a manager
summary: The manager can gain visibility in Work.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - clients/app/src/modules/hr/features/staff/ReportingLines.tsx
---

Work uses direct reporting lines as well as department managers to identify managers connected to project members. Check the staff member first. Selecting a manager saves immediately and can update or create an employee record. Clearing a direct assignment can still leave a connection through the department.
