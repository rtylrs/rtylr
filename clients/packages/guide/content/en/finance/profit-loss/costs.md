---
title: Direct costs and operating expenses
summary: Check how costs are grouped before reading gross profit.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - clients/app/src/modules/finance/shared/hooks/useTax.ts
  - clients/app/src/modules/finance/shared/lib/clients.ts
  - clients/app/src/modules/finance/shared/lib/exports.ts
  - clients/app/src/modules/finance/features/profit-loss/ProfitLoss.tsx
---

This report currently puts approved expenses under operating expenses and returns zero for cost of goods sold. Gross profit therefore equals revenue here. Check the operating expense categories before concluding that no direct costs were incurred.
