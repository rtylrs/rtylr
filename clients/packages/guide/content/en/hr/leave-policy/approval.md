---
title: Paid leave and approval
summary: Check both choices before creating each policy.
sources:
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicyEditForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
---

Paid leave and approval are separate settings. Turning off the approval requirement skips the approval chain, but requests still start as pending. Both choices stay selected as you left them when you create another policy.
