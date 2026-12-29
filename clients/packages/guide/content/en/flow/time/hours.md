---
title: Add hours
summary: Choose the project and task that should receive the time.
sources:
  - clients/app/src/modules/flow/features/time/MyDay.tsx
  - clients/app/src/modules/flow/features/time/AddHours.tsx
  - clients/app/src/modules/flow/features/time/useWorkDay.ts
  - services/onion/contexts/flow-workspaces/src/api/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days/lines.rs
---

Enter hours and minutes separately. For 90 minutes, enter 1 hour and 30 minutes. This form saves the duration you enter without applying the task rounding interval. It marks the entry as billable.
