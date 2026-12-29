---
title: New expense
summary: Check when the expense occurred and how you paid.
sections:
  - supplier
  - receipt
  - submit
sources:
  - clients/app/src/modules/finance/features/expenses/useExpenses.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useExpenses.ts
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/api/records.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/records.rs
  - clients/app/src/modules/finance/features/expenses/NewExpense.tsx
  - clients/app/src/modules/finance/shared/components/ReceiptUpload.tsx
---

Enter a description and an amount greater than zero. Check the date, category and payment method against your receipt. After submission, this browser can remember the payment method for next time. Check it again before submitting another expense.
