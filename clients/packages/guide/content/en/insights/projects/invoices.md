---
title: Project balances
summary: Overdue amounts are already included in outstanding balances.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/projects/ProjectDashboardPage.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsDashboard.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - clients/app/src/modules/insights/shared/components/ProjectDashboardPanel.tsx
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/dashboard.rs
  - services/onion/contexts/insights/src/application/dashboard.rs
  - services/onion/contexts/flow-insights/src/infrastructure/projects.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
---

Amounts in different currencies are added together without conversion. Check each invoice’s currency before using the totals. The figures use invoices linked to this project and exclude drafts, cancellations and void invoices. Outstanding includes positive balances on sent, viewed, partially paid and overdue invoices. The overdue amount is the part marked overdue or past its due date. Do not add the two together.
