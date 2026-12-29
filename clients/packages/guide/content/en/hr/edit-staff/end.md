---
title: Employment end date
summary: Check the status separately from the date.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - clients/app/src/modules/hr/features/staff/StaffEdit.tsx
---

The form saves the employment status and end date as separate values. Entering a date does not select a different status for you. Check both fields before saving and verify the employee record if this person is leaving the business.
