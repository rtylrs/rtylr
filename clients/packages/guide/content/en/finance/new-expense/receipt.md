---
title: Attaching a receipt
summary: Wait for the image to finish uploading.
sources:
  - clients/app/src/modules/finance/features/expenses/useExpenses.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useExpenses.ts
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/api/records.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/records.rs
  - clients/app/src/modules/finance/features/expenses/NewExpense.tsx
  - clients/app/src/modules/finance/shared/components/ReceiptUpload.tsx
---

Choosing or dropping an image starts the upload before you submit the expense. Wait for the upload to finish and check that you selected the right receipt. You still need to submit the form to record the expense.
