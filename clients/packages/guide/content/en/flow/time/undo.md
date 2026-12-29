---
title: Undo a time entry
summary: Remove the entry you just saved.
sources:
  - clients/app/src/modules/flow/features/time/MyDay.tsx
  - clients/app/src/modules/flow/features/time/AddHours.tsx
  - clients/app/src/modules/flow/features/time/useWorkDay.ts
  - services/onion/contexts/flow-workspaces/src/api/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days/lines.rs
---

Undo deletes the saved time entry. It leaves the task in place. To correct the duration, make sure the entry has been removed before saving the right amount.
