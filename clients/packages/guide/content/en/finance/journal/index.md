---
title: Journal
summary: Check both sides of each entry.
sections:
  - entry
  - lines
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

Only posted entries affect account balances. New entries here start as drafts. Use the memo and date to identify the event. Compare the debit and credit totals for the entry. Equal totals tell you it balances, but you still need to check the accounts and amounts.
