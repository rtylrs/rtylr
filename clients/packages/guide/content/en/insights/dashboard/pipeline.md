---
title: Open deals and recurring revenue
summary: Check whether you are looking at potential sales or active contracts.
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

Open pipeline adds the value of open deals. A deal billed monthly counts for twelve months, so the figure can be much larger than a single month’s sales. Recurring revenue uses active monthly and yearly contracts. Neither figure tells you how much customers have paid.
