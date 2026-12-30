---
title: Default currency
summary: Choose the currency used to display amounts in Insights.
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

Enter a currency code such as USD. An empty value falls back to the business currency. Changing the displayed currency does not exchange money or convert the underlying sales. Check the currency of the source records before comparing totals.
