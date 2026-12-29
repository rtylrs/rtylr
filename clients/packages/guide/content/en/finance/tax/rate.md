---
title: Entering a tax rate
summary: Enter a percentage from 0 to 100.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - clients/app/src/modules/finance/shared/hooks/useTax.ts
  - clients/app/src/modules/finance/shared/lib/clients.ts
  - clients/app/src/modules/finance/shared/lib/exports.ts
  - clients/app/src/modules/finance/features/tax/Tax.tsx
  - clients/app/src/modules/finance/features/invoices/NewInvoice.tsx
  - clients/app/src/modules/finance/shared/hooks/useFinanceSettings.ts
---

Enter a name and a number from 0 to 100. For example, enter 5 for a rate of five percent. Check the number before adding the rate. It is stored to two decimal places, and you cannot change it on this page afterwards.
