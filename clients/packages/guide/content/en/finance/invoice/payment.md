---
title: Recording a payment
summary: Use a separate reference for each payment on the invoice.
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

Enter the amount received, payment method, date and reference. The amount must be positive and cannot exceed the balance due. Reusing a reference on this invoice can return the earlier payment without adding a new one. Check the remaining balance after saving.
