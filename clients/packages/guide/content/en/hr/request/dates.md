---
title: Counting days off
summary: Include both your first and last days off.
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

The form blocks past dates. Every calendar day in the range counts, including weekends. Avoid any overlap with pending or approved leave, even on the first or last day. A request crossing New Year counts against each year separately.
