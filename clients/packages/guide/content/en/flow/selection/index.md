---
title: Selected tasks
summary: Check the count before applying a change to the whole selection.
sources:
  - clients/app/src/modules/flow/shared/components/BulkEditBar.tsx
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - services/onion/contexts/flow-workspaces/src/api/hierarchy.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/hierarchy.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_update.rs
  - services/onion/crates/follow-ups/src/work.rs
---

Delete acts immediately without asking you to confirm. Use Archive instead if you might need the tasks again. Each task is updated separately, so a change can succeed for some and fail for others. Check the refreshed list before trying again.
