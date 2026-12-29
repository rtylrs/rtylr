---
title: Attendance in reports
summary: Compare clocked time with logged time.
sources:
  - clients/app/src/modules/flow/features/settings/sections/TimeSection.tsx
  - clients/app/src/modules/flow/features/settings/sections/WorkTypesSection.tsx
  - clients/app/src/modules/flow/shared/stores/timeSettingsStore.ts
  - clients/app/src/modules/flow/features/time/TimeReports.tsx
  - clients/app/src/modules/flow/features/time/MyDay.tsx
  - clients/app/src/modules/flow/features/time/AddHours.tsx
  - clients/app/src/modules/flow/features/tasks/components/TimePanel.tsx
  - services/onion/contexts/flow-workspaces/src/infrastructure/days.rs
  - clients/app/src/modules/flow/features/time/useWorkDay.ts
---

Turn this on to see clocked time and the difference from logged time in team reports. Turning it off hides those columns. It doesn’t remove attendance records.
