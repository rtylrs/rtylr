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

Start with the expense categories to see where approved spending went. Check invoice aging separately to see how long balances have been due. The cash flow section compares daily revenue with expenses. These sections use different dates, so their totals need not match.
