---
title: Receiving stock
summary: Open a sent, approved or partially received order to record a delivery.
sections:
  - warehouse
  - quantities
  - complete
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

Check the products against the delivery and confirm the stock destination. If you opened the receipt from an order, closing the details returns you to that order.
