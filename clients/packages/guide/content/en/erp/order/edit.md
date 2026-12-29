---
title: Editing draft lines
summary: Saving replaces the draft’s full list of lines.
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

Keep every line you still need. Each one needs a product, a quantity of at least 0.001 and a nonnegative unit cost. The limit is 500 lines. A blank cost becomes zero. You cannot approve the order while you are the last person to have edited its lines.
