---
title: Outstanding invoices
summary: Check what clients still owe, including overdue amounts.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - services/onion/contexts/finance-reports/src/infrastructure/dashboard.rs
  - clients/app/src/modules/finance/features/dashboard/Dashboard.tsx
  - clients/app/src/modules/finance/features/dashboard/useDashboard.ts
  - clients/app/src/modules/finance/shared/components/OverdueInvoicesWidget.tsx
---

Outstanding includes the remaining balances of sent, viewed, partially paid and overdue invoices. An unpaid balance becomes late when the due date passes. The overdue amount is already part of the outstanding figure, so adding the two together would count it twice. The overdue list and count can include cancelled invoices even though the overdue amount excludes them.
