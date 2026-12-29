---
title: Logged and estimated hours
summary: Compare estimates with time logged on the same tasks.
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

The comparison leaves out cancelled tasks, archived tasks and tasks without a positive estimate. Time logged on tasks without an estimate won’t appear in this total. Check how many open tasks still need estimates before judging the workload.
