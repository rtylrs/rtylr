---
title: Approved leave by month
summary: Check this view for approved absences.
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/useLeave.ts
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - services/onion/contexts/hr-leave/src/api.rs
  - services/onion/contexts/hr-leave/src/domain.rs
  - services/onion/contexts/hr-leave/src/application.rs
  - services/onion/contexts/hr-leave/src/infrastructure.rs
  - clients/app/src/modules/hr/features/calendar/Calendar.tsx
  - clients/app/src/modules/hr/features/leave/LeaveCalendar.tsx
---

This page shows approved leave only. Each day shows up to two entries before the extra count. The team calendar in the leave area can also include pending requests, so the two views can differ.
