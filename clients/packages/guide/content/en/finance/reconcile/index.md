---
title: Reconciliation
summary: Compare a bank transaction with an invoice before linking them.
sections:
  - auto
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

This screen checks up to 20 recent transactions against up to 200 sent invoices. Suggestions can include different amounts. Check the amount and currency on the invoice before choosing it. Selecting it requests a match immediately. Matching records the link. It does not record a payment on the invoice.
