---
title: Product catalog
summary: Search or filter before exporting products.
sections:
  - import
  - selection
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

The export at the top includes matching products across pages. The selection bar exports only selected products on the current page. Changing pages clears your selection.
