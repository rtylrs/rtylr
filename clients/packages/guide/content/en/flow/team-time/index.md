---
title: Team hours
summary: Compare recorded time with the plan.
sections:
  - unaccounted
  - planned
sources:
  - clients/app/src/modules/flow/features/time/TeamView.tsx
  - clients/app/src/modules/flow/features/time/PlannedWorkload.tsx
  - clients/app/src/modules/flow/features/time/useWorkDay.ts
  - services/onion/contexts/flow-workspaces/src/api/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days/team.rs
  - services/onion/contexts/flow-workspaces/src/domain.rs
  - services/onion/contexts/flow-workspaces/src/domain/planning.rs
---

Logged shows one day. Planned shows two weeks of estimates for assigned tasks. Planned time doesn’t create a time entry.
