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

The preview shows up to 50 rows. You can import up to 500. Fix validation errors before retrying. If the import stops partway through, check the last task and add any missing subtasks. Remove only fully imported rows from the file before retrying to avoid duplicates.
