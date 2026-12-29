---
title: CSV columns
summary: Use the sample headers so Work can match your data.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectList.tsx
  - clients/app/src/modules/flow/features/projects/import/ImportTasksDialog.tsx
  - clients/app/src/modules/flow/features/projects/import/taskImport.ts
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - services/onion/contexts/flow-workspaces/src/api/task_create.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_import.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_create.rs
  - services/onion/contexts/flow-workspaces/src/application/task_create.rs
---

Write a due date as 2027-04-15. Check the assignee’s email address. Assigning a task can add that person to the project. Use an existing project status for the section. A number in the Effort column means minutes. Use 1h 30m for an hour and a half. Separate up to 50 subtask titles per row with a vertical bar.
