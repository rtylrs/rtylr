---
title: Importing products
summary: Use a CSV file with name, sku, category_id and supplier_id.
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

Use positive numeric IDs for categories and suppliers. Check for repeated SKUs and existing products before importing. A duplicate can stop the import before any products are created. A later error can leave earlier rows saved. If a row has no confirmation, check its SKU in the catalog before adding it again.
