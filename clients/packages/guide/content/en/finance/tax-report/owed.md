---
title: How the tax figures are calculated
summary: The Owed figure comes from expenses.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - clients/app/src/modules/finance/shared/hooks/useTax.ts
  - clients/app/src/modules/finance/shared/lib/clients.ts
  - clients/app/src/modules/finance/shared/lib/exports.ts
  - clients/app/src/modules/finance/features/tax/TaxReport.tsx
---

Collected adds tax on invoices paid in the period. Owed adds tax on approved expenses marked as tax deductible, using the expense date. The calculation does not subtract tax payments from collected tax. It cannot tell you how much remains to be paid.
