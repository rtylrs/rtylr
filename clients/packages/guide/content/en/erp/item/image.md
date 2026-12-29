---
title: Uploading a product image
summary: Choosing a file starts the upload immediately.
sources:
  - services/onion/contexts/erp-products/src/api/writes.rs
  - services/onion/contexts/erp-products/src/infrastructure/writes.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/adjustment.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/pos.rs
  - services/onion/contexts/pos-orders/src/infrastructure/checkout.rs
  - services/onion/contexts/pos-register/src/infrastructure/menu.rs
  - services/onion/contexts/erp-inventory/src/infrastructure.rs
  - services/onion/contexts/erp-products/src/domain.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/shared/components/QuickAddProductModal.tsx
  - clients/app/src/modules/erp/shared/components/UnitSelector.tsx
  - clients/app/src/modules/erp/features/products/ProductDetail.tsx
  - clients/app/src/modules/erp/shared/lib/initialWarehouse.ts
  - clients/app/src/modules/erp/features/products/useProducts.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

Check the file before selecting it. Uploading the image and saving the product are separate steps. Wait for the upload to finish before saving the product.
