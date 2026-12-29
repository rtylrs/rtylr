---
title: Supplier bills and expenses
summary: Use this panel as a short overview of Finance records.
sources:
  - services/onion/contexts/finance-bills/src/infrastructure.rs
  - services/onion/contexts/finance-expenses/src/infrastructure/records.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/suppliers/Suppliers.tsx
  - clients/app/src/modules/erp/features/suppliers/useSuppliers.ts
  - clients/app/src/modules/erp/shared/components/SupplierScorecard.tsx
  - clients/app/src/modules/erp/shared/components/SupplierBillHistory.tsx
  - clients/app/src/modules/erp/shared/hooks/queries/useSupplierBills.ts
  - clients/app/src/modules/erp/shared/hooks/queries/useSupplierExpenses.ts
  - services/onion/contexts/erp-suppliers/src/api.rs
  - services/onion/contexts/erp-suppliers/src/application.rs
  - services/onion/contexts/erp-suppliers/src/infrastructure.rs
---

The panel requests up to 50 bills and 50 expenses and displays up to ten entries together. Bills are sorted by due date and expenses by expense date, newest first. Records may be missing if access is limited or a request fails. Check Finance before treating the amounts as a balance.
