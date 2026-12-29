---
title: Assets and reference figures
summary: Keep current balances separate from ledger totals.
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - services/onion/contexts/finance-reports/src/infrastructure/statements.rs
  - clients/app/src/modules/finance/features/balance-sheet/BalanceSheet.tsx
  - clients/app/src/modules/finance/features/balance-sheet/useBalanceSheet.ts
---

The asset total comes from asset accounts. The bank balance and amounts due from clients are shown separately for reference. Adding those figures to assets can double count amounts already in the ledger. Check the accounts behind the total before comparing it with the bank.
