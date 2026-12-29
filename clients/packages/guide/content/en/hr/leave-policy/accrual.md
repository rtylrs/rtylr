---
title: How leave adds up
summary: Enter at least one day per year for a new policy.
sources:
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicyEditForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
---

Accrual is the amount of leave granted per period. You can switch to a monthly amount when editing. The yearly allowance uses twelve times the monthly amount. For example, 1.75 days per month gives 21 days per year.
