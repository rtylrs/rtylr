---
title: Import tasks
summary: Create tasks from a CSV file in this project.
sections:
  - columns
  - summary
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

Start with the sample file and give each task a title. Split large files before uploading. Only the first 500 data rows are included in an import, even if the file contains more.
