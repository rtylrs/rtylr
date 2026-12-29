---
title: Exporting the tax summary
summary: The Paid column always contains zero.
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

This CSV contains one row for the selected period with the collected and owed figures. The export writes zero in the Paid column without looking up any payments. Check your payment records separately before sharing the file.
