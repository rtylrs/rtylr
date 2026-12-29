---
title: Profit and loss
summary: Choose a period before comparing revenue and expenses.
sections:
  - costs
  - margin
  - export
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

Revenue uses the total of invoices paid during the period. Expenses count once approved and use their expense date. An expense approved today can therefore affect an earlier period. Check pending expenses when you compare this report with the monthly spending list. Amounts in different currencies are added without conversion.
