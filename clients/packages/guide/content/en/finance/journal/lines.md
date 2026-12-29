---
title: Debit and credit lines
summary: Enter positive amounts on the appropriate side.
sources:
  - clients/app/src/modules/finance/shared/hooks/useChartOfAccounts.ts
  - clients/app/src/modules/finance/shared/lib/clients.ts
  - clients/app/src/modules/finance/shared/services/financeApi.ts
  - clients/app/src/modules/finance/shared/components/MoneyDisplay.tsx
  - services/onion/contexts/finance-accounts/src/api.rs
  - services/onion/contexts/finance-accounts/src/api/journal.rs
  - services/onion/contexts/finance-accounts/src/domain.rs
  - services/onion/contexts/finance-accounts/src/infrastructure.rs
  - services/onion/contexts/finance-accounts/src/infrastructure/journal.rs
  - clients/app/src/modules/finance/features/journal/Journal.tsx
---

The form starts with one debit and one credit line. Use Add Debit or Add Credit for more lines. Enter positive amounts with at most two decimal places. Use the side of the entry to indicate its direction. The debit and credit totals must be equal and greater than zero.
