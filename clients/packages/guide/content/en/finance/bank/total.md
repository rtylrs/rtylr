---
title: Combined balance
summary: Check the currencies before using this total.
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

The total adds the displayed accounts’ balances and uses the currency from settings to show the result. It makes no exchange rate conversion. If the accounts use different currencies, check each balance in its own currency instead of relying on the combined figure.
