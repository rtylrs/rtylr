---
title: Gross and net margins
summary: Read profit as a share of revenue.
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

Gross margin divides gross profit by revenue. Net margin uses the profit left after operating expenses. Compare the two for the same period. When revenue is zero, a dash appears because a percentage cannot be calculated.
