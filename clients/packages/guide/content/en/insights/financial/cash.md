---
title: Daily cash flow
summary: The net amount is revenue less approved expenses.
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

Amounts in currencies other than the business currency are excluded. The plus amount comes from reported revenue. The minus amount comes from approved expenses on the expense date. An order can contribute revenue before money reaches the bank. Check payment records separately and look for missing sources before relying on a daily total.
