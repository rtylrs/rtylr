---
title: Cycle progress
summary: Check what remains in the cycle.
sections:
  - burndown
  - carry
  - delete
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

Compare open tasks with finished ones. Archived and cancelled tasks are excluded from the count. A task can contribute partial progress when some of its subtasks are complete.
