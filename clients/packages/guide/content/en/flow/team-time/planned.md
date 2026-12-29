---
title: Planned workload
summary: Check how hours are spread over the week.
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

The plan uses effort first, then estimated hours. It spreads time across working days in the task’s date range. If none are working days, it uses every day in the range. Open a cell with hours to see the tasks.
