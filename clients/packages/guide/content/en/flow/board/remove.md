---
title: Remove a status
summary: Check tasks and subtasks before removing a status.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/tasks/useTasks.ts
  - clients/app/src/modules/flow/shared/lib/taskMapper.ts
  - services/onion/contexts/flow-workspaces/src/api/task_search.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_query.rs
  - clients/app/src/modules/flow/features/projects/ProjectBoard.tsx
  - clients/app/src/modules/flow/features/projects/useColumns.ts
  - clients/app/src/modules/flow/features/projects/useBoardViewSettings.ts
  - clients/app/src/modules/flow/features/projects/components/BoardSettingsPanel.tsx
  - clients/app/src/modules/flow/features/projects/components/DeleteStatusDialog.tsx
  - clients/app/src/modules/flow/features/projects/components/StatusSettingsPanel.tsx
  - services/onion/contexts/flow-workspaces/src/api/statuses.rs
  - services/onion/contexts/flow-workspaces/src/api/columns.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/statuses.rs
  - services/onion/contexts/flow-workspaces/src/api/view_settings.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/view_settings.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/statuses/transitions.rs
  - clients/app/src/modules/flow/features/projects/statusUtils.ts
---

Choose a destination when prompted. If the board shows no tasks in this status, it may pick a destination automatically for hidden tasks or subtasks. Check them first. Moving work to a completed status can mark it as done. Keep at least one completed status.
