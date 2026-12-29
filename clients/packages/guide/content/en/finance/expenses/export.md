---
title: Exporting expenses
summary: The CSV follows the current filters across pages.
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

Check the list and filters before you export. The file includes the matching rows loaded across table pages. Check for missing entries in long lists. In register review it can include several months. Each row includes the amount, currency and any receipt link, so check the contents before sharing the file.
