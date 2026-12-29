---
title: Invoice discount
summary: Enter an amount in the invoice currency.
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

A positive amount you enter here is a fixed discount. For example, entering 10 on a USD invoice subtracts $10 before tax. The discount cannot exceed the subtotal. If you cloned a percentage discount, entering a new positive amount changes it to a fixed discount.
