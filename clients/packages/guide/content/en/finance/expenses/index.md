---
title: Expenses
summary: Check which dates the list covers.
sections:
  - totals
  - export
  - approval
sources:
  - clients/app/src/modules/finance/features/expenses/useExpenses.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useExpenses.ts
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/api/records.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/records.rs
  - services/onion/contexts/finance-expenses/src/api/review.rs
  - services/onion/contexts/finance-expenses/src/domain/review.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/register.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/review.rs
  - clients/app/src/modules/finance/features/expenses/expenseDisplay.ts
  - clients/app/src/modules/finance/features/expenses/Expenses.tsx
  - clients/app/src/modules/finance/shared/lib/exports.ts
---

Use the month picker to look up expenses by date. The register review list works differently. It can show entries awaiting review from several months. Some entries can be missing from long lists. Check that the payments you expect are present.
