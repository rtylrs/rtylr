---
title: Correcting a register expense
summary: Saving a correction also approves the expense.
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
  - clients/app/src/modules/finance/features/expenses/ExpenseDetail.tsx
  - clients/app/src/modules/finance/features/expenses/CorrectExpenseModal.tsx
  - clients/app/src/modules/finance/features/expenses/ReviewDecisionModal.tsx
  - clients/app/src/modules/finance/features/expenses/RegisterRateField.tsx
  - clients/app/src/modules/finance/features/expenses/registerRate.ts
  - clients/app/src/modules/finance/features/expenses/useExpenseById.ts
  - services/onion/contexts/pos-orders/src/domain/cash.rs
  - services/onion/contexts/finance-accounts/src/infrastructure/expense_review.rs
  - clients/app/src/modules/finance/shared/hooks/useSettleAccounts.ts
  - clients/app/src/modules/finance/shared/components/ReceiptUpload.tsx
---

Check the category, description, name on the receipt and receipt number. Change the details that are wrong and explain why. If a rate is needed, check the value in the business currency. Saving the correction approves the expense and keeps the original amount paid.
