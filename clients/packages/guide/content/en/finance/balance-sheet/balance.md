---
title: Checking the balance
summary: Compare assets with liabilities plus equity.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - services/onion/contexts/finance-reports/src/infrastructure/statements.rs
  - clients/app/src/modules/finance/features/balance-sheet/BalanceSheet.tsx
  - clients/app/src/modules/finance/features/balance-sheet/useBalanceSheet.ts
---

The report checks whether total assets equal total liabilities plus total equity. If the figures differ, check the date, account balances and posted entries. Equal totals show that the two sides agree. They do not verify that every transaction is recorded.
