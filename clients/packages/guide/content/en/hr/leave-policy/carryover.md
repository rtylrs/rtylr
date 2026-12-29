---
title: Carryover and notice
summary: Enter whole numbers of days, starting at zero.
sources:
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicyEditForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
---

Carryover limits how many unused days can move to the next year. Used and pending days are deducted before the limit applies. Zero allows none. Notice sets how far ahead someone must request leave. A positive notice period is measured from the request time to midnight UTC at the start of the first day, so allow enough full days.
