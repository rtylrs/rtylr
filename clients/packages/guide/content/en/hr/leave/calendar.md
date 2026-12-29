---
title: Team leave calendar
summary: A name on the calendar does not confirm approval.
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

This calendar includes pending and approved leave and shows up to three entries per day before the extra count. Check the month. The department and location menus currently offer no choices. Confirm the request status before arranging cover.
