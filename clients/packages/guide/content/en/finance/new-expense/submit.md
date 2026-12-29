---
title: Submitting an expense
summary: A new expense enters the approval queue.
sources:
  - clients/app/src/modules/finance/features/expenses/useExpenses.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useExpenses.ts
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/api/records.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/records.rs
  - clients/app/src/modules/finance/features/expenses/NewExpense.tsx
  - clients/app/src/modules/finance/shared/components/ReceiptUpload.tsx
---

Check the amount and receipt before submitting. A new expense entered here starts as pending. It can appear in the monthly spending total while it waits for a decision. After approval, you can no longer replace its receipt or delete it from the expense page.
