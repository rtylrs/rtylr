---
title: Adding an account
summary: Create a manual record for the account.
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

Enter a name that distinguishes this account from the others. Choose the account type and check the currency. If you include the last four digits, enter exactly four digits. The form records these details without setting up a live connection to your bank.
