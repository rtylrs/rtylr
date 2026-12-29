---
title: Reviewing expenses
summary: Check the source before deciding how to review an expense.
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

For a pending expense entered in Finance, approving or rejecting it from the table records the decision immediately. Open a register expense to review the original payment and see which actions are available. A register expense can already count as a cost while awaiting review.
