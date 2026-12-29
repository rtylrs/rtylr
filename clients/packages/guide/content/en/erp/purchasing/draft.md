---
title: Creating a draft
summary: Choose a supplier and enter an order number and expected delivery date.
sources:
  - clients/app/src/modules/erp/shared/lib/draftLines.ts
  - clients/app/src/modules/erp/shared/hooks/useDraftLines.ts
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

The delivery date starts seven days ahead. Choose a product on each line you start. Complete or remove unfinished lines before saving. Include at least one and at most 500 lines. Use quantities of 0.001 or more and a nonnegative cost per unit. If you leave costs blank, saving stops. Choose “Use 0 for blank costs” only if all those costs are zero, then save again. This form sets tax to zero. Creating a draft does not add stock.
