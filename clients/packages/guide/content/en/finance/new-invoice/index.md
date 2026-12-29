---
title: Creating an invoice
summary: Check the dates, items and final amount before saving.
sections:
  - client
  - project
  - contract
  - tax
  - discount
  - send
sources:
  - clients/app/src/modules/finance/features/invoices/useInvoices.ts
  - services/onion/contexts/finance-invoices/src/api.rs
  - services/onion/contexts/finance-invoices/src/domain.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/api/draft.rs
  - services/onion/contexts/finance-invoices/src/domain/draft.rs
  - services/onion/contexts/finance-invoices/src/infrastructure/draft.rs
  - clients/app/src/modules/finance/features/invoices/NewInvoice.tsx
  - clients/app/src/modules/finance/shared/components/ClientSelect.tsx
  - clients/app/src/modules/finance/shared/components/LineItemRow.tsx
  - clients/app/src/modules/finance/shared/components/TaxBreakdown.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useWorkProjects.ts
---

Choose the client and check both dates. The due date can be the issue date or a later day. Add the items you are billing for, then review the discount, taxes and total before you save the invoice.
