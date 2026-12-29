---
title: Exporting invoices
summary: Choose a status before downloading the CSV file.
sources:
  - clients/app/src/modules/finance/features/invoices/useInvoices.ts
  - services/onion/contexts/finance-invoices/src/api.rs
  - services/onion/contexts/finance-invoices/src/domain.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/api/draft.rs
  - services/onion/contexts/finance-invoices/src/domain/draft.rs
  - services/onion/contexts/finance-invoices/src/infrastructure/draft.rs
  - clients/app/src/modules/finance/features/invoices/Invoices.tsx
  - clients/app/src/modules/finance/shared/components/InvoiceStatusFilter.tsx
  - clients/app/src/modules/finance/shared/lib/exports.ts
  - clients/app/src/modules/finance/shared/components/SendInvoiceModal.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useInvoices.ts
  - services/onion/contexts/hr-time/src/api.rs
  - services/onion/contexts/hr-time/src/application.rs
  - services/onion/contexts/hr-time/src/infrastructure.rs
---

The CSV includes invoices across pages for the selected status, regardless of which rows you check. Neither file includes a currency column. Check currencies before importing. The Xero file uses account code 200 and the tax type “Tax on Sales” for every row.
