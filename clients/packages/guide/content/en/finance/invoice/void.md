---
title: Voiding an invoice
summary: For an invoice that has no payment.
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

Voiding requests cancellation. A cancelled invoice cannot return to draft or accept new payments. An invoice that already has a payment cannot be voided, so Void is not shown on it.
