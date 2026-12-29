---
title: Time rounding
summary: Check how many minutes a task entry will record.
sources:
  - clients/app/src/modules/flow/features/settings/sections/TimeSection.tsx
  - clients/app/src/modules/flow/features/settings/sections/WorkTypesSection.tsx
  - clients/app/src/modules/flow/shared/stores/timeSettingsStore.ts
  - clients/app/src/modules/flow/features/time/TimeReports.tsx
  - clients/app/src/modules/flow/features/time/MyDay.tsx
  - clients/app/src/modules/flow/features/time/AddHours.tsx
  - clients/app/src/modules/flow/features/tasks/components/TimePanel.tsx
---

When you log time on a task, the duration rounds to the nearest interval. With rounding set to 15 minutes, a 5-minute entry counts as 15 minutes. Turn rounding off to keep the exact minutes. The separate hours form uses the minutes you enter.
