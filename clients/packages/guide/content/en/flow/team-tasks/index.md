---
title: Team tasks
summary: Find out who has work coming up and what still needs an owner.
sources:
  - clients/app/src/modules/flow/features/tasks/TeamTasks.tsx
  - clients/app/src/modules/flow/shared/filters/useShowCompleted.ts
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
---

This list covers top-level tasks in projects you created, own or belong to. Under each name, tasks appear in order of due date. Tasks without a due date come last in each group. Look at the end of the list for tasks nobody has taken on. A person with no tasks matching your filters won’t appear.
