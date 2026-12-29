---
title: Expense categories
summary: Group similar expenses to compare spending.
sections:
  - delete
sources:
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/infrastructure.rs
  - clients/app/src/modules/finance/features/categories/Categories.tsx
  - clients/app/src/modules/finance/features/expenses/Expenses.tsx
  - clients/app/src/modules/finance/shared/hooks/useExpenseCategories.ts
---

Choose a category when you record an expense. The expense list uses categories to filter the table and group spending for the month. Use names that distinguish similar costs, and check the existing categories before adding another one.
