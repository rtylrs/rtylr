---
title: My tasks
summary: Find work assigned to you across projects.
sources:
  - clients/app/src/modules/flow/features/tasks/MyIssues.tsx
  - clients/app/src/modules/flow/shared/filters/useShowCompleted.ts
  - clients/app/src/modules/flow/features/tasks/useMyIssues.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/dashboard.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/dashboard.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_page.rs
---

This list leaves out subtasks and archived tasks. Use Show completed to include tasks assigned to you that were completed in the past 14 days. If you are looking for something older, check the project itself.
