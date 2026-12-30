---
title: Sending selected invoices
summary: Confirm each invoice separately.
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
  - clients/app/src/modules/finance/shared/lib/sendChecks.ts
  - clients/app/src/modules/finance/shared/lib/incompleteLines.ts
  - clients/app/src/modules/finance/features/invoices/BulkSendDialog.tsx
---

When you select several invoices, check the list for missing email addresses and unfinished drafts. You can leave flagged invoices out if others are ready. Confirm each invoice separately. Marking one as sent without an address sends no email. If you stop partway through, clear any invoices you already sent before restarting.
