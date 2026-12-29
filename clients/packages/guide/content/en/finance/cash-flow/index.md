---
title: Cash flow
summary: Check the selected period and the dates behind the chart.
sections:
  - net
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - services/onion/contexts/finance-reports/src/infrastructure/statements.rs
  - services/onion/internal/modules/finance/sql/schema/finance/schema.sql
  - clients/app/src/modules/finance/features/cash-flow/CashFlow.tsx
  - clients/app/src/modules/finance/features/cash-flow/useCashFlow.ts
  - clients/app/src/modules/finance/shared/components/CashFlowChart.tsx
---

The chart groups paid invoice totals and approved expenses by date. An invoice contributes its total on the payment date or, if that date is missing, the issue date. Approved expenses use their expense date. Check those dates if the chart differs from individual payments on a bank statement. Amounts in different currencies are added without conversion.
