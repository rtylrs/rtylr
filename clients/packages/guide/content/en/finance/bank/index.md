---
title: Bank accounts
summary: Review balances and transactions by account.
sections:
  - total
  - connect
  - balance
sources:
  - clients/app/src/modules/finance/shared/hooks/useBankAccounts.ts
  - clients/app/src/modules/finance/shared/lib/clients.ts
  - clients/app/src/modules/finance/shared/services/financeApi.ts
  - clients/app/src/modules/finance/shared/components/MoneyDisplay.tsx
  - services/onion/contexts/finance-accounts/src/api/bank.rs
  - services/onion/contexts/finance-accounts/src/domain.rs
  - services/onion/contexts/finance-accounts/src/infrastructure/bank.rs
  - services/onion/contexts/finance-accounts/src/api/feeds.rs
  - services/onion/contexts/finance-accounts/src/infrastructure/feeds.rs
  - clients/app/src/modules/finance/features/bank-feeds/BankFeeds.tsx
---

The list shows up to 20 recent transactions. Choose an account to filter the list. Choose it again to see transactions across accounts. You can record an account here for manual tracking. Adding its details alone does not connect to your bank or fetch a statement.
