---
title: Tax summary
summary: Check the selected period and the source of each amount.
sections:
  - owed
  - export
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

The two figures use different records. Collected uses tax on paid invoices. The amount labelled Owed comes from approved expenses marked as tax deductible. Check the underlying invoices and expenses before using these totals. The report does not calculate a payment deadline. Amounts in different currencies are added without conversion.
