---
title: Deciding on team leave
summary: Check the employee and dates before making a decision.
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

You cannot approve your own request. If there are several approval levels, approving can move the request to the next reviewer. Final approval moves the days from pending to used. To reject, enter a reason. Rejection releases the pending days.
