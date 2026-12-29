---
title: Work carried over
summary: Check where unfinished work came from.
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

Carried tasks moved here from an earlier cycle. When completing a cycle, review where each unfinished task will go. You can return it to the backlog, cancel it or move it to the next cycle if one is available.
