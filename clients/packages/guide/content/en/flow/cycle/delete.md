---
title: Delete a cycle
summary: Check whether you still need the cycle history.
sources:
  - clients/app/src/modules/flow/features/cycles/CycleDetail.tsx
  - clients/app/src/modules/flow/features/cycles/cycleModel.ts
  - clients/app/src/modules/flow/shared/components/BurndownChart.tsx
  - clients/app/src/modules/flow/features/projects/backlog/CycleDialogs.tsx
  - clients/app/src/modules/flow/features/projects/ProjectBacklog.tsx
  - services/onion/contexts/flow-workspaces/src/api/cycles.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/cycles.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/cycle_planning.rs
---

Deleting the cycle removes its task links and its record of work carried forward. The tasks stay in the project. For an active cycle, use Plan in Backlog to complete it and keep its history.
