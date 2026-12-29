---
title: Line items and tax
summary: Enter the tax percentage for each item.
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

Give each item a description, a positive quantity and a positive unit price. Check the tax rate on each line. Enter a number from 0 to 100, such as 5 for a five percent rate. The invoice discount reduces the amount subject to tax.
