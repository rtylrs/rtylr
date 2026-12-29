---
title: Writing off a rejected expense
summary: Use a write-off when the money will not come back.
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

A write-off counts the rejected payment as a cost. Give a reason and enter the exchange rate if requested. Check whether the money has already been returned before confirming. You cannot settle the expense after writing it off.
