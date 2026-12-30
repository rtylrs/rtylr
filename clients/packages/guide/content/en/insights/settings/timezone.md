---
title: Time zone
summary: Use a recognized time zone name.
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

The time zone is saved here, but no report uses this setting. Use a time zone identifier such as Asia/Beirut or UTC. An empty value defaults to UTC. Check the time zone shown on individual reports as well. The register report can use the business time zone when deciding which day includes a transaction.
