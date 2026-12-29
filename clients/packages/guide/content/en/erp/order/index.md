---
title: Purchase order details
summary: Check the destination, ordered quantities and received quantities before acting.
sections:
  - edit
  - send
  - approve
  - receive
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

Compare the subtotal and tax with the order total. The history shows changes to the order and can take time to update. Check the current status before repeating an action.
