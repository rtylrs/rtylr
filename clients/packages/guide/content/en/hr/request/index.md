---
title: Requesting leave
summary: You need a linked employee record and a leave type.
sections:
  - policy
  - dates
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
  - clients/app/src/modules/hr/features/leave/LeaveRequestForm.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
---

If the form cannot find your employee record, ask HR to check the link to your account. If there are no leave types, someone with access to leave policies needs to create one. Requests start as pending.
