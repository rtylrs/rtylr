---
title: Allowing backorders
summary: A tracked product can be sold at checkout even when stock is short.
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

Check whether you can supply the missing units before allowing backorders. The option does not replenish stock or create a purchase order.
