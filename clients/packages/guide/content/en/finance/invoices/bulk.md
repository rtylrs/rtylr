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
---

Check the invoices before you start. Each confirmation shows an internal ID. After each successful send, the next confirmation opens. If you stop partway through, invoices you already sent can stay selected. Clear those selections before restarting to avoid sending twice.
