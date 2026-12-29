---
title: Receiving warehouse
summary: Check where the newly received stock will go.
sources:
  - services/onion/contexts/erp-purchases/src/domain.rs
  - clients/app/src/modules/erp/shared/lib/initialWarehouse.ts
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/adjustment.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/purchasing/Receiving.tsx
  - clients/app/src/modules/erp/features/purchasing/usePurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/erp-purchases/src/application.rs
  - services/onion/contexts/erp-purchases/src/infrastructure.rs
---

The form starts with the active default warehouse from settings, or the only active warehouse if there is just one. With several available and no usable default, choose one. If no warehouse is shown, check the destination before continuing because the system can choose it automatically.
