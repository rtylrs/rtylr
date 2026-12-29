---
title: Deleting a category
summary: You can only delete an unused category.
sources:
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/infrastructure.rs
  - clients/app/src/modules/finance/features/categories/Categories.tsx
  - clients/app/src/modules/finance/features/expenses/Expenses.tsx
  - clients/app/src/modules/finance/shared/hooks/useExpenseCategories.ts
---

Check whether any expenses still use the category. Finance blocks deletion if an expense refers to it, even if that expense falls outside the month you are viewing. If only the name needs to change, edit the category instead.
