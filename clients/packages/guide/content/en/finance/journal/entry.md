---
title: Creating a journal entry
summary: Give the entry a memo and a date no later than today.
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

Describe the event in the memo and choose its date. The form rejects future dates. Select an active account for each line. Creating the entry saves a draft. Only posted entries affect account balances. This screen has no posting action.
