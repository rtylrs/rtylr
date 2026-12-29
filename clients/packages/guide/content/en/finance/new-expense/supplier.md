---
title: Supplier or vendor name
summary: Decide whether to link this expense to a supplier record.
sources:
  - clients/app/src/modules/finance/features/expenses/useExpenses.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useExpenses.ts
  - services/onion/contexts/finance-expenses/src/api.rs
  - services/onion/contexts/finance-expenses/src/api/records.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/records.rs
  - clients/app/src/modules/finance/features/expenses/NewExpense.tsx
  - clients/app/src/modules/finance/shared/components/ReceiptUpload.tsx
---

Select a supplier to link the expense to that record and use the supplier’s name. If you only need to record a name, leave the supplier unselected and type the vendor’s name. Typing the name alone creates no supplier link.
