---
title: Low stock threshold
summary: Enter a whole number of zero or more.
sources:
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/pos.rs
  - services/onion/contexts/erp-inventory/src/infrastructure.rs
  - services/onion/contexts/erp-products/src/api.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/settings/Settings.tsx
  - clients/app/src/modules/erp/shared/hooks/queries/useErpSettings.ts
  - clients/app/src/modules/erp/shared/lib/initialWarehouse.ts
  - clients/app/src/modules/erp/shared/components/QuickAddProductModal.tsx
  - clients/app/src/modules/erp/features/purchasing/Receiving.tsx
  - services/onion/contexts/erp-settings/src/api.rs
  - services/onion/contexts/erp-settings/src/application.rs
  - services/onion/contexts/erp-settings/src/infrastructure.rs
---

Check each product’s own threshold. The product form sends zero when its threshold is blank. With a threshold of zero, an active product with stock tracking enabled appears in low stock alerts only when its quantity reaches zero or below.
