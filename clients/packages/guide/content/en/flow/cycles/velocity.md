---
title: Cycle velocity
summary: Compare planned points with completed points.
sources:
  - clients/app/src/modules/flow/features/cycles/Cycles.tsx
  - clients/app/src/modules/flow/features/cycles/VelocityChart.tsx
  - clients/app/src/modules/flow/features/cycles/cycleModel.ts
  - services/onion/contexts/flow-workspaces/src/api/cycles.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/cycles.rs
  - services/onion/contexts/flow-workspaces/src/domain/cycles.rs
---

The chart uses up to six completed cycles for the selected project. Below the bars, the label shows completed points first and committed points second. The average uses completed points. Tasks without points add nothing to that total.
