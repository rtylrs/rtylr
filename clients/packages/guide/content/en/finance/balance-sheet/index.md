---
title: Balance sheet
summary: Choose a date to see the ledger through that day.
sections:
  - assets
  - equity
  - balance
sources:
  - services/onion/contexts/finance-reports/src/api.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
  - services/onion/contexts/finance-reports/src/domain.rs
  - services/onion/contexts/finance-reports/src/application.rs
  - services/onion/contexts/finance-reports/src/infrastructure/statements.rs
  - clients/app/src/modules/finance/features/balance-sheet/BalanceSheet.tsx
  - clients/app/src/modules/finance/features/balance-sheet/useBalanceSheet.ts
---

The statement uses active accounts in the business currency and posted journal entries through the chosen date. Check the date before comparing periods. The separate bank, receivables, payables and any inventory figures use current records, so they can differ from the ledger on an earlier date.
