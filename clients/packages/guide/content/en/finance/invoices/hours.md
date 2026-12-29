---
title: Billing for time
summary: Check the selected hours and the client before creating a draft.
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

The selected hours go into one draft without rates or a client email. Both dates start at today. The app then asks HR to mark the entries as invoiced. If that step fails, check for the draft before trying again.
