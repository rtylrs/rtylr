---
title: Finance dashboard
summary: Compare this month’s paid invoices and approved expenses.
sections:
  - outstanding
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

Revenue counts paid invoices. An invoice still awaiting payment is outside that figure. Expenses use the expense date and must be approved to count. Check the pending expenses before you use the monthly profit figure to compare months. Amounts in different currencies are added without conversion.
