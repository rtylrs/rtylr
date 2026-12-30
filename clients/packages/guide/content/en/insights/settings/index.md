---
title: Insights settings
summary: Review the reporting defaults for this business.
sections:
  - currency
  - fiscal
  - timezone
  - remove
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

Check the currency, fiscal year start and time zone together. Saving sends all three values. If you have read access only, ask someone who can edit Insights settings to make changes. Report schedules have their own permission and deletion action.
