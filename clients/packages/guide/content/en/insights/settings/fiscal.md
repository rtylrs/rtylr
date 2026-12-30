---
title: Fiscal year start
summary: Enter the month and day with two digits each.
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

The fiscal year start is saved here, but no report uses it. Enter the month first, then a hyphen and the day. For a fiscal year beginning on July 1, enter 07-01. Leave out the year. An empty field defaults to January 1 when you save the settings.
