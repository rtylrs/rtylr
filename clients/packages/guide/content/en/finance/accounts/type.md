---
title: Account type
summary: Check the type before creating the account.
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
  - clients/app/src/modules/finance/features/chart-of-accounts/ChartOfAccounts.tsx
---

New accounts created here start with a zero balance in USD. The code is optional. For assets and expenses, posted debits increase the balance and credits reduce it. For liabilities, equity and revenue, the effect is reversed. Choose the type that fits the account.
