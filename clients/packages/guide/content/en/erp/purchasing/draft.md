---
title: Creating a draft
summary: Choose a supplier and enter an order number and expected delivery date.
sources:
  - services/onion/contexts/erp-purchases/src/domain.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/purchasing/Purchasing.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderLineFields.tsx
  - clients/app/src/modules/erp/features/purchasing/PurchaseOrderActions.tsx
  - clients/app/src/modules/erp/features/purchasing/usePurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/erp-purchases/src/application.rs
  - services/onion/contexts/erp-purchases/src/infrastructure.rs
---

The delivery date starts seven days ahead. Only rows with a product and a positive quantity go into the draft. Include at least one and at most 500 lines. Use quantities of 0.001 or more and a nonnegative cost per unit. A blank cost becomes zero. This form sets tax to zero. Creating a draft does not add stock.
