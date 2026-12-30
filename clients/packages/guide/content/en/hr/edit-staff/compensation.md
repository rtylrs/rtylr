---
title: Changing pay rates
summary: Enter 0 to remove a rate. A cleared field is not accepted.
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

Review salary, hourly rate and overtime rate separately. Enter a nonnegative amount for each one you want to keep. To remove an amount, enter 0: a cleared field is not accepted when an amount was saved. Check all three before saving other profile changes.
