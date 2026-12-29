---
title: Automatic matching
summary: An equal amount alone can trigger a match.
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
  - clients/app/src/modules/finance/features/reconcile/Reconcile.tsx
  - clients/app/src/modules/finance/features/reconcile/reconcileHelper.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useInvoices.ts
---

For each transaction, the app picks the first candidate with the same amount, ignoring the sign. It does not compare clients or currencies. Check for duplicate amounts before starting. Matches are saved one at a time. If a later match fails, earlier successes remain.
