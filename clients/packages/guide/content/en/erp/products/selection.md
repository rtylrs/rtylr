---
title: Deleting selected products
summary: The delete action starts immediately for every selected product.
sources:
  - services/onion/contexts/erp-products/src/api/writes.rs
  - services/onion/contexts/erp-products/src/infrastructure/writes.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/products/Products.tsx
  - clients/app/src/modules/erp/features/products/useProducts.ts
  - clients/app/src/modules/erp/shared/components/BulkActionBar.tsx
  - clients/app/src/modules/erp/shared/components/ImportCSV.tsx
  - clients/app/src/modules/erp/features/products/ProductImport.tsx
  - clients/app/src/modules/erp/features/products/importProducts.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

Check the selection before you delete. Each product is deleted separately, so some deletions can succeed even if you see an error. Reload the list before trying again.
