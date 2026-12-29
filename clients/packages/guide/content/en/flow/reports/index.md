---
title: Time reports
summary: Compare recorded hours for the selected period.
sections:
  - totals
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

Select a date range to see totals for the team members you can see. If you only see logged hours, check the attendance display in your time settings.
