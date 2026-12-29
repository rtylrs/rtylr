---
title: Labour cost
summary: Check whether the figure includes all billable time.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
  - clients/app/src/modules/flow/features/projects/ProjectDashboard.tsx
  - clients/app/src/modules/flow/features/projects/projectSummary.ts
  - clients/app/src/modules/flow/features/projects/components/ProjectSummaryCards.tsx
  - services/onion/contexts/hr-timesheets/src/infrastructure.rs
---

This figure uses billable time entries for the project and the hourly rates recorded in HR. A partial cost means some time has no hourly rate. Check employee rates before using the figure as a total.
