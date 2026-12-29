---
title: Using a signed contract
summary: Choosing a contract replaces the current items and notes.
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

Choose the contract before entering items by hand. The form replaces the list with one line for a single billing period and replaces your notes with a contract reference and the default notes. Check the client separately. Choosing a contract leaves the client selection unchanged.
