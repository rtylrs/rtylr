---
title: Invoice aging
summary: Balances are grouped by days past the due date.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/financial/Financial.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsFinancial.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/infrastructure/sales.rs
---

Balances in different currencies are added together without conversion. Check the currency of each invoice before using a total. The report checks invoices created in the last twelve months with a balance still due. It excludes drafts and paid, cancelled or void invoices. An invoice due today is current. Check Finance for older invoices before you use the total to follow up on payments.
