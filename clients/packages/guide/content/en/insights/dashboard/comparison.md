---
title: Reading the change
summary: The comparison covers the month so far.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/dashboard/Dashboard.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsDashboard.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - clients/app/src/modules/insights/shared/hooks/queries/useRevenue.ts
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsFinancial.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/dashboard.rs
  - services/onion/contexts/insights/src/application/dashboard.rs
  - services/onion/contexts/insights/src/infrastructure/sales.rs
  - services/onion/contexts/insights/src/domain/span.rs
  - services/onion/contexts/crm-sales/src/infrastructure/dashboard.rs
---

The main figures start on the first day of this month in the business time zone. They are compared with the same part of last month, up to the end of that month if it was shorter. Margin here uses revenue less approved expenses as a percentage of revenue.
