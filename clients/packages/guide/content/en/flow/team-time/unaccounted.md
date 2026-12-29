---
title: Unaccounted time
summary: Check the difference between attendance and time entries.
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

Subtract logged time from clocked time. A positive number means some clocked time has no matching duration in the entries. A negative number means more time was logged than clocked. Check both records before correcting either.
