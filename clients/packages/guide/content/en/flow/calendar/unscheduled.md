---
title: Tasks without dates
summary: Give an open task a due date.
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

This list shows open tasks with neither a start date nor a due date. If you can edit the task, drag it from the side panel onto a day to set its due date. To add a separate start date, open the task.
