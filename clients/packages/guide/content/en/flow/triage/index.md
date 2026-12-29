---
title: Triage
summary: Find open tasks that still need planning.
sources:
  - clients/app/src/modules/flow/features/triage/Triage.tsx
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
---

A top-level task appears here if it is in the backlog, has no priority or has no due date. Check all three before moving on. For example, setting a deadline won’t clear a task from this list if it still has no priority.
