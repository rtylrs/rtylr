---
title: Default warehouse
summary: Choose the location you normally use for stock.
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

Opening stock and receiving forms can preselect this warehouse when it is active. With only one active warehouse, the forms can choose that one instead. At checkout, a branch uses its linked active warehouse or a unique active warehouse with the same name before falling back to this default.
