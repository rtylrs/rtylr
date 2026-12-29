---
title: Operations settings
summary: Review these business settings before saving.
sections:
  - defaults
  - warehouse
  - threshold
  - notifications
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

You need permission to manage Operations settings to change them. Choose a warehouse before saving. Check the values on each product and receipt as well.
