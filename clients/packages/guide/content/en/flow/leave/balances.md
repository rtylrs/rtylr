---
title: Leave balances
summary: Check how pending requests affect your balance.
sources:
  - clients/app/src/modules/flow/features/leave/LeaveScreen.tsx
  - clients/app/src/modules/flow/features/leave/RequestLeaveDialog.tsx
  - clients/app/src/modules/flow/features/leave/useLeave.ts
  - clients/app/src/modules/flow/shared/hooks/useMyEmployeeId.ts
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/api.rs
---

The remaining balance subtracts both used days and days in pending requests from your entitlement. A day can already be deducted while you’re still waiting for approval.
