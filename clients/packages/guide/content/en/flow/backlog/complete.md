---
title: Complete a cycle
summary: Decide what happens to each unfinished task.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/useCurrentProject.ts
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - clients/app/src/modules/flow/features/projects/ProjectBacklog.tsx
  - clients/app/src/modules/flow/features/projects/backlog/backlogModel.ts
  - clients/app/src/modules/flow/features/projects/backlog/CycleDialogs.tsx
  - services/onion/contexts/flow-workspaces/src/api/cycles.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/cycle_planning.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/cycles.rs
  - services/onion/contexts/flow-workspaces/src/application/cycles.rs
  - services/onion/contexts/flow-workspaces/src/domain/cycles.rs
---

Check each destination before confirming. Open tasks default to the next cycle if there is one, otherwise to the backlog. Archived tasks default to the backlog. Cancelling a task changes its status, so choose the backlog if you want to plan it later.
