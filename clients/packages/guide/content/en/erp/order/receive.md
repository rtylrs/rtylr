---
title: Opening a receipt
summary: Opening the receiving screen leaves stock unchanged.
sources:
  - services/onion/contexts/erp-purchases/src/domain.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderDetail.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderLinesEditor.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderLineFields.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderHistory.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderActions.tsx
  - clients/app/src/modules/erp/features/purchasing/usePurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/erp-purchases/src/application.rs
  - services/onion/contexts/erp-purchases/src/infrastructure.rs
---

You can open a sent, approved or partially received order here. Check the warehouse and the quantities already received before recording another delivery.
