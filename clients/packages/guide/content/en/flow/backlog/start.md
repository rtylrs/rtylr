---
title: Start a cycle
summary: Check the length and goal before starting.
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

Only one cycle can be active in a project. Complete the current cycle first. Starting a cycle replaces the planned dates. It starts today in UTC, and the length you choose sets the new end date.
