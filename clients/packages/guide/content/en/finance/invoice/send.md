---
title: Sending an invoice by email
summary: Check the client’s address before you confirm.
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
  - clients/app/src/modules/finance/shared/lib/sendChecks.ts
  - clients/app/src/modules/finance/shared/lib/incompleteLines.ts
---

Check the email address. If it is missing, you can confirm to mark the invoice as sent without emailing it. For a draft, review any lines flagged for a missing description or a unit price that is missing or no higher than zero.

Sending again can queue another email. Even after a partial payment, the email shows the full invoice total and due date. It omits the remaining balance.
