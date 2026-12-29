---
title: Project dashboard
summary: Find overdue work and see how tasks are distributed.
sections:
  - hours
  - cost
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

The breakdown by person shows up to eight rows. The number at the end counts all tasks in that row. On wider screens you can also compare open tasks and their estimated hours.
