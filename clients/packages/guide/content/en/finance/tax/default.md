---
title: Default tax rate
summary: Changing the default affects new invoice lines.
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

You can make an existing rate the default or choose that option when adding a rate. The previous rate loses its default status. New invoice lines start with the default rate. Check each line on a copied invoice because it can retain an earlier rate.
