---
title: Recording a receipt
summary: If nothing arrived, close without confirming. All zeros can approve the order.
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

With all quantities at zero, Mark Received can immediately approve a sent order if you have approval rights and did not create it or last edit its lines. No stock is added. Otherwise, when recording positive totals, only the increase enters stock. The receipt is partial until all ordered quantities are reached.
