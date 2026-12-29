---
title: Monthly spending
summary: The cards keep the month’s totals when you filter the table.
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

Spending includes pending expenses and leaves out rejected ones. The total shows each currency separately. The breakdown by category uses only the business currency. The cards use the entries loaded for the month. Search and filters narrow the table only. Check for missing entries in long lists.
