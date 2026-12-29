---
title: Currency and default tax
summary: Enter the tax rate as a percentage between 0 and 100.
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

Select the currency used for display in Operations. Check the tax on each product. The product form sends zero when you leave its tax rate blank.
