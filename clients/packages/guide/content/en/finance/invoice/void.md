---
title: Voiding an invoice
summary: Check for payments before confirming.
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

Voiding requests cancellation. A cancelled invoice cannot return to draft or accept new payments. If the invoice is partially paid, its status can stay unchanged even after a success message. Check the status and payment history before issuing a replacement.
