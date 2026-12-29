---
title: Time totals
summary: Read the difference between attendance and logged work.
sources:
  - clients/app/src/modules/flow/features/time/TimeReports.tsx
  - clients/app/src/modules/flow/features/settings/sections/TimeSection.tsx
  - clients/app/src/modules/flow/features/time/useWorkDay.ts
  - services/onion/contexts/flow-workspaces/src/api/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/days/team.rs
  - services/onion/contexts/flow-workspaces/src/domain.rs
  - clients/app/src/modules/flow/shared/stores/timeSettingsStore.ts
---

Clocked time runs from start to finish minus breaks. If either time is missing, it counts as zero. Subtract logged time to get unaccounted time. Positive and negative days can cancel each other out, so check individual days before drawing conclusions.
