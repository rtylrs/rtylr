---
title: Stock and expiry alerts
summary: Keep checking stock and expiry dates directly.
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

Select Save settings to store your preferences. These switches do not confirm that alerts are delivered. The expiry report currently returns no batch dates. Check each batch before using or selling stock.
