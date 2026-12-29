---
title: Liabilities and equity
summary: See how net income contributes to equity.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - services/onion/contexts/finance-reports/src/infrastructure/statements.rs
  - clients/app/src/modules/finance/features/balance-sheet/BalanceSheet.tsx
  - clients/app/src/modules/finance/features/balance-sheet/useBalanceSheet.ts
---

Liabilities and equity have separate account totals. Equity also includes net income from posted revenue and expense entries through the chosen date. The separate payables figure uses pending and overdue bills. It can differ from the liability accounts in the ledger.
