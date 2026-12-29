---
title: Project backlog
summary: Decide what to work on in the next cycle.
sections:
  - capacity
  - start
  - complete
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

A cycle is a period set aside for a group of tasks. Review unplanned work and move tasks into a cycle when the team is ready to take them on. Check the estimated workload before starting the cycle.
