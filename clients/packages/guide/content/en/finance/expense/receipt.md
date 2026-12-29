---
title: Changing a receipt
summary: Adding or removing a receipt saves the change immediately.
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

Check the image before attaching it. Uploading a new receipt or removing the current one updates this expense without a separate save step. Wait for confirmation. Once an expense is approved, you can view the attached receipt but cannot replace it here.
