---
title: Request time off
summary: Check the leave type and both dates before sending.
sources:
  - clients/app/src/modules/flow/features/leave/LeaveScreen.tsx
  - clients/app/src/modules/flow/features/leave/RequestLeaveDialog.tsx
  - clients/app/src/modules/flow/features/leave/useLeave.ts
  - clients/app/src/modules/flow/shared/hooks/useMyEmployeeId.ts
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/api.rs
---

Choose the type that applies to this absence. The dates include weekends and both endpoints. Some types require advance notice. For one day, choose the same date twice. If there are no types to choose from, ask HR to set them up.
