---
title: Remaining work
summary: Compare the actual work left with a steady pace.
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

You can switch from tasks to points when at least one task in the chart has points. A task without points counts as zero in the points view. The chart uses the current set of tasks and their completion dates, so changing the scope can also change the line for earlier days.
