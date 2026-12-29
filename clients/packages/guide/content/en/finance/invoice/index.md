---
title: Invoice details
summary: Compare the total with the payments recorded so far.
sections:
  - project
  - clone
  - void
  - send
  - payment
sources:
  - clients/app/src/modules/finance/features/invoices/useInvoices.ts
  - services/onion/contexts/finance-invoices/src/api.rs
  - services/onion/contexts/finance-invoices/src/domain.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/api/draft.rs
  - services/onion/contexts/finance-invoices/src/domain/draft.rs
  - services/onion/contexts/finance-invoices/src/infrastructure/draft.rs
  - clients/app/src/modules/finance/features/invoices/InvoiceDetail.tsx
  - clients/app/src/modules/finance/features/invoices/NewInvoice.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useWorkProjects.ts
  - clients/app/src/modules/finance/shared/components/SendInvoiceModal.tsx
  - clients/app/src/modules/finance/shared/components/RecordPaymentModal.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useInvoices.ts
---

Check the invoice number and client before recording a payment or emailing the invoice. The balance due is the invoice amount less recorded payments. A Sent status alone tells you neither how much the client has paid nor whether an email arrived.
