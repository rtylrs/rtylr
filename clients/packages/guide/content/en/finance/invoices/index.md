---
title: Invoices
summary: Find the invoice and check its status before taking action.
sections:
  - exports
  - bulk
  - hours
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

A partially paid invoice can display as Sent but be missing from the Sent tab. Use the full list to find it. Open the invoice and check payments and the balance due before asking the client for payment.
