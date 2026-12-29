---
title: Project timeline
summary: Compare task dates by person or milestone.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
  - clients/app/src/modules/flow/features/projects/ProjectTimeline.tsx
  - clients/app/src/modules/flow/features/projects/timeline/timelineModel.ts
---

A bar shows when a task is scheduled. Above the grid you can open up to 12 tasks with neither a start date nor a due date. Open a task to change its dates. You can’t move the bars here.
