---
title: Project overview
summary: See how much of the project is complete.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
  - clients/app/src/modules/flow/features/projects/ProjectOverview.tsx
  - clients/app/src/modules/flow/features/projects/useProjectOverview.ts
---

Progress is the share of tasks with a completed status. The count leaves out subtasks, archived tasks and cancelled work. A large task counts just as much as a small one, regardless of estimated hours.
