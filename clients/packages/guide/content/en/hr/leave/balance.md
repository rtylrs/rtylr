---
title: Remaining leave
summary: Pending days already reduce the available balance.
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
  - clients/app/src/modules/hr/features/leave/Leave.tsx
  - clients/app/src/modules/hr/features/leave/LeaveBalances.tsx
  - clients/app/src/modules/hr/features/leave/TeamLeave.tsx
  - clients/app/src/modules/hr/features/leave/LeaveCalendar.tsx
  - clients/app/src/modules/hr/features/calendar/Calendar.tsx
---

Subtract used days and pending days from the entitlement for that leave type and year. For example, with 20 days granted, five used and two pending, you have 13 days left. Do not subtract the pending days again.
