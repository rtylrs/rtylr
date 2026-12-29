---
title: Suppliers
summary: Check contact details, payment terms and activity status in the supplier cards.
sections:
  - history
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

The active count and export use the full supplier list across pages. Creating a supplier requires a company name, email, city and country. The supplier starts active with blank payment terms.
