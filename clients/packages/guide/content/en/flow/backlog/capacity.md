---
title: Cycle capacity
summary: Compare planned work with the time available to the team.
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

Capacity counts eight hours per person each weekday from Monday through Friday. Approved leave reduces that time when leave data is available. If you see a warning about leave, check absences before committing to the work.
