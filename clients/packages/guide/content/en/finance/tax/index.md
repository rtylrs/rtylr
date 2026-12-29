---
title: Tax rates
summary: Check the name and percentage before adding a rate.
sections:
  - rate
  - default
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

You can add tax rates and choose a default for new invoice lines. Check the name and rate carefully before adding one. This page offers no action to edit or remove an existing rate. Check which rate is marked as the default.
