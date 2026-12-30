---
title: Insights overview
summary: Compare this month’s performance with the same part of last month.
sections:
  - comparison
  - pipeline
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

The order count includes unpaid and cancelled orders. Start with revenue, orders, customers and margin. Check for a warning about missing sales before using a total. Other cards depend on the data available for your business. Open a project to look more closely at its work and hours.
