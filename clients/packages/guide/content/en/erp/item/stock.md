---
title: Opening stock and stock edits
summary: When editing, the stock field represents the total across locations.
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

For a new product with opening stock, check the warehouse before saving. When editing an existing product, enter the intended total, not the amount to add. To set the stock to zero, enter 0: a cleared field is not accepted when the product had stock. An edit applies the difference at the default stock location. Check the current total before saving.
