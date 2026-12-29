---
title: Project list
summary: Edit task details directly in the grid.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
  - clients/app/src/modules/flow/features/projects/ProjectList.tsx
  - clients/app/src/modules/flow/features/projects/list/ListCells.tsx
  - services/onion/contexts/flow-workspaces/src/api/task_create.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_update.rs
---

On a keyboard, focus an editable cell and press Enter or F2 to start editing. In a text field, pressing Enter or leaving the field saves your change. Press Escape before leaving the field to cancel the edit.
