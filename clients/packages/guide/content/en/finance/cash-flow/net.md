---
title: Net cash flow
summary: Compare inflows and outflows for the period.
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

Net cash flow subtracts the approved expenses shown as outflows from paid invoice totals shown as inflows. A negative result means outflows exceeded inflows in the period. To check the balance in a specific bank account, open that account separately.
