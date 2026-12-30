---
title: Financial overview
summary: Review approved spending, open invoices and daily cash flow.
sections:
  - aging
  - cash
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/financial/Financial.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsFinancial.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/infrastructure/sales.rs
---

The expense categories and daily cash flow use the same expense dates. Their approved expense totals should match for the same period. Cash flow compares daily revenue with those expenses. Check invoice aging separately for overdue balances.
