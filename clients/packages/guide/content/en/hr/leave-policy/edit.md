---
title: Changing a leave allowance
summary: Check the converted amount before saving.
sources:
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicyEditForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
---

Switching from annual to monthly divides the allowance by twelve. Switching back multiplies it by twelve. The form rounds to two decimal places. If monthly leave has already accrued, switching to annual can leave employees without another grant this year. Check balances after saving.
