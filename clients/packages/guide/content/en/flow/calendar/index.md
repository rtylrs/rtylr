---
title: Work calendar
summary: Find tasks by date across projects.
sections:
  - schedule
  - unscheduled
sources:
  - clients/app/src/modules/flow/features/calendar/Calendar.tsx
  - clients/app/src/modules/flow/features/calendar/PlanningGrid.tsx
  - clients/app/src/modules/flow/features/calendar/UnscheduledPanel.tsx
  - clients/app/src/modules/flow/features/calendar/useCalendarScheduling.ts
  - clients/app/src/modules/flow/shared/lib/calendarSpans.ts
  - clients/app/src/modules/flow/shared/lib/monthGrid.ts
  - clients/app/src/modules/flow/shared/components/CalendarAgenda.tsx
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_update.rs
---

Use the calendar to plan work across projects. The phone agenda uses due dates. A task with only a start date may be missing. On a larger screen, use the grid to compare dates. Open a task to check its exact start and due dates.
