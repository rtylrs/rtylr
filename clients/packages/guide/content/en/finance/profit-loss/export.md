---
title: Exporting profit and loss
summary: The CSV summarizes one period.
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

Check the selected period before downloading. The file has one row with revenue, cost of goods sold, gross profit, operating expenses and net profit. Use the report on screen to see the category breakdown and margins. Those details are left out of the file.
