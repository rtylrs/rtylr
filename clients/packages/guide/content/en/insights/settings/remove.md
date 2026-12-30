---
title: Deleting a schedule
summary: The bin removes the schedule immediately.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/settings/Settings.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsSettings.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - clients/app/src/features/settings/settingsRoutes.tsx
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/reports.rs
  - services/onion/contexts/insights/src/infrastructure/schedules.rs
  - services/onion/contexts/insights/src/infrastructure/register.rs
---

Check the template, frequency, delivery channel and recipient before pressing the bin. The page sends the deletion request straight away. You will not get another confirmation or an undo button. Removing a schedule is separate from saving the reporting defaults.
