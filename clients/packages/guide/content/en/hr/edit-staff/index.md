---
title: Editing a staff profile
summary: Changes can also update the employee record.
sections:
  - manager
  - end
  - compensation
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

Check the person’s identity before saving. Saving a staff profile can update a matching employee record or create one when there is no match. Check the linked account and email before changing contact details, department or employment status.
