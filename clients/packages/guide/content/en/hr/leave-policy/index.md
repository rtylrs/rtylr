---
title: Leave policies
summary: Review the settings for each type of leave.
sections:
  - edit
  - accrual
  - carryover
  - approval
sources:
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicyEditForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
---

Each new policy starts with an annual allowance. Choose whether the leave is paid and whether it requires approval before creating the policy. The edit form does not offer those two choices.
