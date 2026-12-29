---
title: Cycle dates
summary: Check the last day of the cycle.
sources:
  - clients/app/src/modules/flow/features/cycles/Cycles.tsx
  - clients/app/src/modules/flow/features/cycles/VelocityChart.tsx
  - clients/app/src/modules/flow/features/cycles/cycleModel.ts
  - services/onion/contexts/flow-workspaces/src/api/cycles.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/cycles.rs
  - services/onion/contexts/flow-workspaces/src/domain/cycles.rs
---

The start and end dates both count. A one-week cycle starting on Monday ends on Sunday. If you change the start date with a preset length selected, check the new end date before saving.
