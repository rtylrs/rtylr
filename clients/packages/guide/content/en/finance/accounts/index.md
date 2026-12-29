---
title: Chart of accounts
summary: Find the ledger account used for an entry.
sections:
  - type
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

Search by name or code and narrow the list by type. Search and the journal picker use the first 50 accounts. Only posted entries affect balances. Adding an account here creates a ledger record. It does not set up a connection to a bank.
