---
title: Change task dates
summary: Check which dates will change when you drag a task.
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

If you can edit the task, moving a bar on the grid shifts its dates together and keeps its length. Drag an edge to change the date at that end. These changes update the task for everyone who can see it.
