---
title: Check the preview
summary: Check the row count and correct any issues before importing.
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

The preview shows up to 50 rows, but the import can create tasks from up to 500. If the server rejects rows during validation, fix the file before trying again. If the import stops after creating some tasks, check the list and remove those rows from your file to avoid duplicates.
